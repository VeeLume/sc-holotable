//! A loadout's flight performance under the legacy IFCS the PU runs
//! (LIVE 5.0: `IFCSGameModeParams_Default.enableNewModel` is false).

use std::collections::HashMap;
use std::f64::consts::FRAC_PI_2;

use sc_extract::RecordCollection;
use sc_extract::generated::EThrusterType;
use sc_items::Items;
use sc_items_ship_components::{
    AeroSurface, ShipComponentKind, ShipComponents, ThrustInAir, Thruster,
};
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::{Mounted, Port, Transform, Vehicle, Vehicles};

/// Standard gravity, m/s², for accelerations in G.
const G: f64 = 9.80665;

/// How well a thruster has to line up with a direction to count for it: the
/// cosine the client compares with, 45°.
const ALIGNED: f64 = 0.707;

/// How much of a surface the air pushes against: edge on, and flat on. Not in
/// the data, the client builds it in (`sub_144c6fbc0`).
const EDGE_ON: f64 = 0.025;
const FLAT_ON: f64 = 1.0;

/// A loadout's flight figures.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Flight {
    /// Hull plus everything mounted, docked vehicles included, kg.
    pub mass: f64,
    /// `scmSpeed`, `boostSpeedForward` / `Backward`, `maxSpeed`, m/s.
    pub scm_speed: f32,
    pub boost_speed_forward: f32,
    pub boost_speed_backward: f32,
    pub max_speed: f32,
    /// deg/s: pitch, roll, yaw; boosted × the afterburner's angular
    /// velocity multipliers.
    pub angular_velocity: [f32; 3],
    pub angular_velocity_boosted: [f32; 3],
    /// G per direction, and boosted × the afterburner's acceleration
    /// multipliers. `None` when the hull has no helper for a thruster's
    /// port, so that nothing says which way it pushes.
    pub acceleration: Option<Accelerations>,
    pub acceleration_boosted: Option<Accelerations>,
    /// Hydrogen burnt at full thrust, SCU per minute, per thruster type:
    /// `thrustCapacity` / 10 kN × `fuelBurnRatePer10KNewtonRN` per second
    /// (`FUN_1447adbf0`). Nothing burns at rest (the flight controller adds
    /// no idle cost).
    pub hydrogen_burn: Burn,
    /// What the loadout's hydrogen tanks hold, SCU.
    pub hydrogen_capacity: f64,
    /// What air pushes against in straight flight nose first, m², with the
    /// flight controller's factor on drag in it (5 on every ship), so larger
    /// than the ship looks: see [`drag`](Self::drag). 0 on the few vehicles
    /// whose flight controller names no surface, such as the Dragonfly, the
    /// Nox and the X1.
    pub drag_area: f64,
    /// What air leaves of the ship's thrust: see
    /// [`thrust_share`](Self::thrust_share).
    pub thrust_in_air: Option<ThrustInAir>,
}

/// Hydrogen per minute at full thrust, SCU, by thruster type.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Burn {
    pub main: f64,
    pub retro: f64,
    pub maneuver: f64,
}

/// Accelerations per direction, G.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Accelerations {
    pub forward: f64,
    pub backward: f64,
    pub left: f64,
    pub right: f64,
    pub up: f64,
    pub down: f64,
}

impl Flight {
    /// The flight figures of `loadout` on `vehicle`, with `frames` from
    /// [`flight_frames`](crate::flight_frames); `None` without a flight
    /// controller.
    ///
    /// Acceleration per direction is the thrust that way over the mass,
    /// times the flight controller's linear scale, as the client caches it
    /// (`FUN_1447e2230`, the same in 5.0): for each of the six directions
    /// every thruster swivels towards it as far as its own range and its
    /// port's let it, and counts by the cosine that is left when that is
    /// above 0.707. One thruster can so count for several directions.
    /// VTOL-only thrusters are left out.
    ///
    /// ```no_run
    /// # use sc_extract::{AssetSource, RecordCollection};
    /// # fn f(assets: &AssetSource, vehicles: &sc_vehicles::Vehicles,
    /// #      items: &sc_items::Items,
    /// #      components: &sc_items_ship_components::ShipComponents) {
    /// use sc_vehicles::{Flight, flight_frames};
    ///
    /// for (_, ship) in vehicles.listed() {
    ///     let frames = flight_frames(assets, ship);
    ///     let flight = Flight::compute(ship, &ship.stock, vehicles, items, components, &frames);
    ///     if let Some(a) = flight.and_then(|f| f.acceleration) {
    ///         println!("strafe {:.1} G", a.right);
    ///     }
    /// }
    /// # }
    /// ```
    pub fn compute(
        vehicle: &Vehicle,
        loadout: &[Mounted],
        vehicles: &Vehicles,
        items: &Items,
        components: &ShipComponents,
        frames: &HashMap<String, Transform>,
    ) -> Option<Self> {
        let mut mass = f64::from(vehicle.hull_mass().unwrap_or(0.0));
        let mut thrust = Some([0.0f64; 6]); // +x, -x, +y, -y, +z, -z
        let mut control = None;
        let mut burn = Burn::default();
        let mut hydrogen_capacity = 0.0;
        let mut stack: Vec<(&Mounted, Option<&str>, bool)> =
            loadout.iter().map(|m| (m, None, false)).collect();
        while let Some((m, outer, docked)) = stack.pop() {
            let Some(item) = m.item else {
                continue;
            };
            let carried = vehicles.get(&item);
            if let Some(v) = carried {
                mass += f64::from(v.hull_mass().unwrap_or(0.0));
            } else if let Some(kg) = items.get(&item).and_then(|i| i.mass) {
                mass += f64::from(kg);
            }
            let sheet = components.get(&item);
            if !docked {
                if control.is_none() {
                    control = sheet.and_then(|s| s.flight.clone());
                }
                if let Some(s) = sheet
                    && s.kind == ShipComponentKind::FuelTank
                {
                    hydrogen_capacity += s
                        .capacity
                        .as_ref()
                        .and_then(|c| c.to_scu())
                        .map_or(0.0, f64::from);
                }
                if let Some(t) = sheet.and_then(|s| s.thruster.as_ref())
                    && !t.only_active_in_vtol
                {
                    let per_min = f64::from(t.thrust_capacity) / 1e4 * t.fuel_burn_per_10kn * 60.0;
                    match t.thruster_type {
                        EThrusterType::Main => burn.main += per_min,
                        EThrusterType::Retro => burn.retro += per_min,
                        _ => burn.maneuver += per_min,
                    }
                    let port = outer.is_none().then(|| vehicle.port(&m.port)).flatten();
                    match frame(frames, &m.port, outer) {
                        Some(f) => {
                            if let Some(thrust) = &mut thrust {
                                push(thrust, f, &Swivel::of(t, port), t.thrust_capacity);
                            }
                        }
                        None => {
                            warn!(port = %m.port, "thruster port has no hull helper");
                            thrust = None;
                        }
                    }
                }
            }
            let port = outer.unwrap_or(&m.port);
            stack.extend(
                m.children
                    .iter()
                    .map(|c| (c, Some(port), docked || carried.is_some())),
            );
        }
        let control = control?;
        let scaled = |thrust: [f64; 6], positive: [f32; 3], negative: [f32; 3]| {
            let g = |i: usize| {
                let scale = [positive, negative][i % 2][i / 2];
                let n = thrust[i] * f64::from(scale);
                if mass > 0.0 { n / mass / G } else { 0.0 }
            };
            Accelerations {
                right: g(0),
                left: g(1),
                forward: g(2),
                backward: g(3),
                up: g(4),
                down: g(5),
            }
        };
        let (p, n) = (control.positive_linear_scale, control.negative_linear_scale);
        let acceleration = thrust.map(|t| scaled(t, p, n));
        let (acceleration_boosted, angular_velocity_boosted) = match &control.afterburner {
            Some(ab) => {
                let times = |a: [f32; 3], b: [f32; 3]| std::array::from_fn(|i| a[i] * b[i]);
                let p = times(p, ab.accel_multiplier_positive);
                let n = times(n, ab.accel_multiplier_negative);
                (
                    thrust.map(|t| scaled(t, p, n)),
                    times(control.max_angular_velocity, ab.angular_velocity_multiplier),
                )
            }
            None => (acceleration, control.max_angular_velocity),
        };
        Some(Self {
            mass,
            scm_speed: control.scm_speed,
            boost_speed_forward: control.boost_speed_forward,
            boost_speed_backward: control.boost_speed_backward,
            max_speed: control.max_speed,
            angular_velocity: control.max_angular_velocity,
            angular_velocity_boosted,
            acceleration,
            acceleration_boosted,
            hydrogen_burn: burn,
            hydrogen_capacity,
            drag_area: drag_area(&control.aero_surfaces) * f64::from(control.drag_multiplier),
            thrust_in_air: control.thrust_in_air,
        })
    }

    /// How hard air of a density, kg/m³, slows the ship when it flies nose
    /// first at a speed, m/s: in m/s², `density / 2 * speed² * drag_area /
    /// mass`.
    ///
    /// The client adds up the surfaces the flight controller names
    /// (`sub_144bee630`); the hull's shape, its landing gear and what is
    /// mounted count for nothing, and cargo only by its mass, which
    /// [`mass`](Self::mass) does not include. A Hermes in the game is slowed
    /// just as much, within the 1 % it was measured to; no other ship was
    /// compared.
    ///
    /// It holds for a ship that flies where it points. Belly or side first
    /// the drag is many times that, and its surfaces lift and turn the ship
    /// too, which is not read.
    ///
    /// ```no_run
    /// # fn f(flight: sc_vehicles::Flight, air: impl Fn(f64) -> f64) {
    /// // The fastest it can fly level 5 km up; `air` is the density there.
    /// let density = air(5_000.0);
    /// if let Some(a) = flight.acceleration {
    ///     let push = a.forward * 9.80665 * flight.thrust_share(density);
    ///     let speed = (push / flight.drag(density, 1.0)).sqrt();
    ///     println!("{:.0} m/s", speed.min(flight.max_speed.into()));
    /// }
    /// # }
    /// ```
    pub fn drag(&self, density: f64, speed: f64) -> f64 {
        if self.mass <= 0.0 {
            return 0.0;
        }
        0.5 * density * speed * speed * self.drag_area / self.mass
    }

    /// The share of its thrust, and so of each
    /// [`acceleration`](Self::acceleration), the ship has left in air of a
    /// density, kg/m³. 1 in vacuum and 0.56 from 1.5 kg/m³ on, the same for
    /// every ship of LIVE 5.0.
    pub fn thrust_share(&self, density: f64) -> f64 {
        self.thrust_in_air.as_ref().map_or(1.0, |t| t.at(density))
    }
}

/// What air from straight ahead pushes against, m². Air along a surface's own
/// x does nothing.
fn drag_area(surfaces: &[AeroSurface]) -> f64 {
    let of = |s: &AeroSurface| {
        let [(sx, cx), (sy, _), (sz, cz)] =
            (s.orientation).map(|d| f64::from(d).to_radians().sin_cos());
        // Straight ahead in the surface's own frame: its y and z parts.
        let along = cz * cx + sz * sy * sx;
        let across = sz * sy * cx - cz * sx;
        let seen = along.hypot(across);
        if seen < 1e-6 {
            return 0.0;
        }
        // 0 edge on, 1 flat on.
        let tilt = 1.0 - ((along / seen).clamp(-1.0, 1.0).acos() / FRAC_PI_2 - 1.0).abs();
        let share = EDGE_ON + (FLAT_ON - EDGE_ON) * tilt;
        f64::from(s.size[0]) * f64::from(s.size[1]) * share * seen * seen
    };
    surfaces.iter().map(of).sum()
}

/// The frame of a thruster's port, or of the outermost port above it (a
/// thruster mounted on a bracket).
fn frame<'a>(
    frames: &'a HashMap<String, Transform>,
    port: &str,
    outer: Option<&str>,
) -> Option<&'a Transform> {
    frames
        .get(&port.to_ascii_lowercase())
        .or_else(|| outer.and_then(|o| frames.get(&o.to_ascii_lowercase())))
}

/// How far a thruster turns in its port: least and most, radians.
struct Swivel {
    pitch: [f64; 2],
    yaw: [f64; 2],
}

impl Swivel {
    /// What the thruster's own range and its port's have in common
    /// (`FUN_1447b95c0`). A port that names none holds it still: with its
    /// thrusters free, the Vulture would accelerate at four times its rate.
    fn of(t: &Thruster, port: Option<&Port>) -> Self {
        let both = |own: [f32; 2], port: Option<[f32; 2]>| {
            let [least, most] = port.unwrap_or_default();
            [own[0].max(least), own[1].min(most)].map(|d| f64::from(d).to_radians())
        };
        Self {
            pitch: both(t.pitch, port.and_then(|p| p.pitch)),
            yaw: both(t.yaw, port.and_then(|p| p.yaw)),
        }
    }

    /// The way it pushes when it turns towards `d` as far as it can, both in
    /// the port's frame (`FUN_14478e940`): the pitch and yaw to `d`, each
    /// weighted by how much of `d` lies in its plane and held to its range.
    fn towards(&self, d: [f64; 3]) -> [f64; 3] {
        // Below this the client takes a component for 0.
        let [x, y, z] = normalize(d.map(|c| if c.abs() < 0.001 { 0.0 } else { c }));
        let turn = |angle: f64, [least, most]: [f64; 2]| {
            // Straight back is as far one way as the other: the range says
            // which.
            let back = std::f64::consts::PI - angle.abs() < 0.001;
            let way = if least + most > 0.0 { 1.0 } else { -1.0 };
            let angle = if back { angle.abs() * way } else { angle };
            // As the client does it: the least wins over the most.
            if angle < least {
                least
            } else {
                angle.min(most)
            }
        };
        let pitch = turn(z.atan2(y) * (y * y + z * z), self.pitch);
        let yaw = turn((-x).atan2(y) * (x * x + y * y), self.yaw);
        let along = |cos: f64| normalize([-yaw.sin(), cos, pitch.sin()]);
        let [by_pitch, by_yaw] = [along(pitch.cos()), along(yaw.cos())];
        let near = |v: [f64; 3]| dot(v, [x, y, z]);
        if near(by_pitch) < near(by_yaw) {
            by_yaw
        } else {
            by_pitch
        }
    }
}

/// Add a thruster to every direction it can push in.
fn push(thrust: &mut [f64; 6], frame: &Transform, swivel: &Swivel, capacity: f32) {
    // The port's axes in the ship's frame; helpers can be scaled.
    let axes: [[f64; 3]; 3] =
        std::array::from_fn(|c| normalize(std::array::from_fn(|r| f64::from(frame[r][c]))));
    for (i, thrust) in thrust.iter_mut().enumerate() {
        let mut d = [0.0; 3];
        d[i / 2] = if i % 2 == 0 { 1.0 } else { -1.0 };
        let local = axes.map(|a| dot(a, d));
        let aligned = dot(swivel.towards(local), local);
        if aligned > ALIGNED {
            *thrust += f64::from(capacity) * aligned;
        }
    }
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn normalize(v: [f64; 3]) -> [f64; 3] {
    let n = dot(v, v).sqrt();
    if n > 0.0 { v.map(|c| c / n) } else { v }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEVEL: Transform = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
    ];

    fn thrust(frame: &Transform, pitch: [f64; 2], yaw: [f64; 2]) -> [f64; 6] {
        let rad = |r: [f64; 2]| r.map(f64::to_radians);
        let swivel = Swivel {
            pitch: rad(pitch),
            yaw: rad(yaw),
        };
        let mut t = [0.0; 6];
        push(&mut t, frame, &swivel, 1000.0);
        t.map(f64::round)
    }

    #[test]
    fn a_fixed_thruster_counts_within_45_degrees() {
        assert_eq!(thrust(&LEVEL, [0.0; 2], [0.0; 2])[2..4], [1000.0, 0.0]);
        // Pushes right and 20 degrees up (Centaurus
        // hardpoint_thruster_mav_front_side_left): strafe only.
        let (s, c) = 20f32.to_radians().sin_cos();
        let side = [[0.0, c, -s, 0.0], [-1.0, 0.0, 0.0, 0.0], [0.0, s, c, 0.0]];
        let t = thrust(&side, [0.0; 2], [0.0; 2]);
        assert_eq!(t, [940.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn a_swivelling_thruster_counts_for_each_direction_it_reaches() {
        // Forward by default, down to its left and right by yaw.
        let t = thrust(&LEVEL, [0.0; 2], [-90.0, 90.0]);
        assert_eq!(t, [1000.0, 1000.0, 1000.0, 0.0, 0.0, 0.0]);
        // One-sided, as a hull port narrows it: a positive yaw turns left.
        let t = thrust(&LEVEL, [0.0; 2], [0.0, 60.0]);
        assert_eq!(t, [0.0, 866.0, 1000.0, 0.0, 0.0, 0.0]);
        // Pitch reaches up; straight back is reached by a full turn.
        let t = thrust(&LEVEL, [0.0, 180.0], [0.0; 2]);
        assert_eq!(t, [0.0, 0.0, 1000.0, 1000.0, 1000.0, 0.0]);
    }

    /// The Hermes' surfaces (LIVE 5.0): wings and fins edge on, and one plate
    /// the air hits flat.
    #[test]
    fn a_ship_drags_by_the_plate_and_a_little_by_its_wings() {
        let surface = |x: f32, y: f32, orientation: [f32; 3]| AeroSurface {
            size: [x, y],
            orientation,
        };
        let plate = surface(18.0, 9.0, [90.0, 0.0, 0.0]);
        let mut all = vec![plate, surface(12.0, 45.0, [0.0; 3])];
        all.push(surface(9.0, 50.0, [0.0, 90.0, 0.0]));
        all.extend([surface(6.5, 15.0, [0.0; 3]); 2]);
        all.push(surface(10.0, 3.0, [0.0; 3]));
        all.extend([surface(6.0, 5.0, [0.0, 90.0, 0.0]); 2]);
        let area = drag_area(&all);
        assert!((area - 193.875).abs() < 1e-3, "{area}");
        // With its span along the way the air slips past.
        assert!(drag_area(&[surface(5.0, 5.0, [0.0, 0.0, 90.0])]) < 1e-6);
    }
}
