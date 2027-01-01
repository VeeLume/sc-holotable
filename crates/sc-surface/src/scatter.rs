//! The rocks and plants on a body.

use std::collections::HashSet;

use sc_extract::{Guid, RecordCollection};

use crate::cell::Cell;
use crate::cover::{Cover, Growing};
use crate::object_preset::{ObjectGroup, ObjectPreset, ObjectPresets, ObjectRecipe};
use crate::pattern::{PatternPoint, pattern};
use crate::site::around;
use crate::vector::{Vector, cross, dot, length, sub, unit};
use crate::{Sea, Surface};

/// Distance the client measures the slope of the ground over, m.
const SLOPE_STEP: f64 = 2.0;
/// Things stand on the ice where the ground is not higher over it, m.
const ICE_MARGIN: f64 = 0.1;

/// A rock, tree or other large thing on the ground of a body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceObject<'a> {
    /// What it is.
    pub recipe: &'a ObjectRecipe,
    /// What it stands there with.
    pub group: &'a ObjectGroup,
    /// Of the model's origin, in the body's frame, m.
    pub position: [f64; 3],
    /// The model's X, Y and Z axes in the body's frame, of length 1.
    pub axes: [[f64; 3]; 3],
    /// Size as a multiple of the model's.
    pub scale: f64,
}

/// A point of the pattern on the ground.
struct Spot {
    seed: u32,
    /// The ground, or the ice over it.
    position: Vector,
    up: Vector,
    normal: Vector,
    /// 1 minus the cosine of the ground's tilt.
    slope: f64,
    on_ice: bool,
    /// Over the sea; `None` on a body without one.
    over_sea: Option<f64>,
    on_coast: bool,
    growing: Growing,
}

/// The table of Doom's random numbers, which the client uses here too.
const RANDOM: [u8; 256] = [
    0, 8, 109, 220, 222, 241, 149, 107, 75, 248, 254, 140, 16, 66, 74, 21, 211, 47, 80, 242, 154,
    27, 205, 128, 161, 89, 77, 36, 95, 110, 85, 48, 212, 140, 211, 249, 22, 79, 200, 50, 28, 188,
    52, 140, 202, 120, 68, 145, 62, 70, 184, 190, 91, 197, 152, 224, 149, 104, 25, 178, 252, 182,
    202, 182, 141, 197, 4, 81, 181, 242, 145, 42, 39, 227, 156, 198, 225, 193, 219, 93, 122, 175,
    249, 0, 175, 143, 70, 239, 46, 246, 163, 53, 163, 109, 168, 135, 2, 235, 25, 92, 20, 145, 138,
    77, 69, 166, 78, 176, 173, 212, 166, 113, 94, 161, 41, 50, 239, 49, 111, 164, 70, 60, 2, 37,
    171, 75, 136, 156, 11, 56, 42, 146, 138, 229, 73, 146, 77, 61, 98, 196, 135, 106, 63, 197, 195,
    86, 96, 203, 113, 101, 170, 247, 181, 113, 80, 250, 108, 7, 255, 237, 129, 226, 79, 107, 112,
    166, 103, 241, 24, 223, 239, 120, 198, 58, 60, 82, 128, 3, 184, 66, 143, 224, 145, 224, 81,
    206, 163, 45, 63, 90, 168, 114, 59, 33, 159, 95, 28, 139, 123, 98, 125, 196, 15, 70, 194, 253,
    54, 14, 109, 226, 71, 17, 161, 93, 186, 87, 244, 138, 20, 52, 123, 251, 26, 36, 17, 46, 52,
    231, 232, 76, 31, 221, 84, 37, 216, 165, 212, 106, 197, 242, 98, 43, 39, 175, 254, 145, 190,
    84, 118, 222, 187, 136, 120, 163, 236, 249,
];

/// 0..1.
pub(crate) fn random(at: u32) -> f64 {
    f64::from(RANDOM[at as usize & 255]) / 255.0
}

/// `from` moved towards `to`.
fn blend(from: Vector, to: Vector, share: f64) -> Vector {
    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * share)
}

/// Axes with Z along `up`, turned about it.
pub(crate) fn upright(up: Vector, angle: f64) -> [Vector; 3] {
    let mut side = [up[1], -up[0], 0.0];
    if dot(side, side) < f64::from(f32::EPSILON) {
        side = [1.0, 0.0, 0.0];
    }
    let (sin, cos) = angle.sin_cos();
    let across = cross(up, side);
    let x = unit(std::array::from_fn(|i| side[i] * cos + across[i] * sin));
    let z = unit(up);
    [x, cross(z, x), z]
}

/// Whether bare rock shows on ground of a slope, for a group that moves the
/// slope it begins at.
pub(crate) fn is_rock(slope: f64, offset: f64, rock_slope: f64, humidity: u8) -> bool {
    let humid = (f64::from(humidity) / 255.0 - 1.0) * 1.4 + 1.0;
    let over = (slope + offset - rock_slope) / (1.0 - rock_slope + offset).max(0.001);
    (over.clamp(0.0, 1.0) * humid).min(1.0) >= 0.01
}

/// Axes turned about the body's own X, Y and Z in turn.
fn tumbled(angles: [f64; 3]) -> [Vector; 3] {
    let [(sa, ca), (sb, cb), (sc, cc)] = angles.map(f64::sin_cos);
    [
        [cc * cb, sc * cb, -sb],
        [cc * sb * sa - sc * ca, cc * ca + sc * sb * sa, cb * sa],
        [sc * sa + cc * sb * ca, sc * sb * ca - cc * sa, cb * ca],
    ]
}

impl Spot {
    /// The one group that stands here, by the client's rolls, and a number for
    /// all of it. `coast` is a preset that adds its groups.
    fn group<'a>(
        &self,
        preset: Option<&'a ObjectPreset>,
        coast: Option<&'a ObjectPreset>,
        rock_slope: f64,
    ) -> Option<(&'a ObjectGroup, u32)> {
        let spot = self;
        let groups = |p: Option<&'a ObjectPreset>| p.map_or(&[][..], |p| p.groups.as_slice());
        let (own, added) = (groups(preset), groups(coast));
        let count = (own.len() + added.len()) as u32;
        // The client takes the seed through an f32.
        let first = spot.seed as f32 as u64 as u32;
        let mut state = u64::from(spot.seed);
        let bare = |offset| is_rock(spot.slope, offset, rock_slope, spot.growing.humidity);
        (0..count).find_map(|k| {
            let at = (first.wrapping_add(k) % count) as usize;
            let group = own.get(at).unwrap_or_else(|| &added[at - own.len()]);
            state = state.wrapping_mul(0x343FD).wrapping_add(0x26_9EC3);
            let number = (state >> 16) as u32;
            let roll = f64::from(number) / 4_294_967_296.0 * 100.0;
            let high = (spot.over_sea)
                .is_none_or(|height| height > group.heights[0] && height <= group.heights[1]);
            let stands = !group.objects.is_empty()
                && group.chance > roll
                && high
                && spot.growing.within(group.growth)
                && bare(group.rock_offset) == group.on_rock
                && !(group.on_rock && coast.is_some());
            stands.then_some((group, number.wrapping_add(k)))
        })
    }
}

impl Surface {
    /// The large rocks and plants within `distance` metres of a position,
    /// measured from the ground below it. In no order.
    ///
    /// `min_level` leaves out everything the game shows only from nearer
    /// ([`ObjectRecipe::level`]) and makes the call faster: 0 for all, 5 for
    /// trees and cliffs. All of a square kilometre takes about 10 ms on one
    /// thread and is some 2,000 to 16,000 things, by the body.
    ///
    /// `None` when the surface was not read
    /// [with ground types](Self::read_with_ground_types), and on Nyx I, whose
    /// newer planet format has another rule, which is not known here.
    ///
    /// Grass, pebbles and other small things are
    /// [`ground_cover`](Self::ground_cover). In neither is what rivers add on
    /// their banks. What the game keeps clear around buildings is left out as it
    /// does it.
    ///
    /// Of a group with a [cluster](ObjectRecipe::cluster) both that and the
    /// single things come: show one or the other, as
    /// [`ObjectGroup::swap_level`] says.
    pub fn objects<'a>(
        &'a self,
        presets: &'a ObjectPresets,
        position: [f64; 3],
        distance: f64,
        min_level: u8,
    ) -> Option<impl Iterator<Item = SurfaceObject<'a>> + 'a> {
        let cover = self.cover.as_ref()?;
        let from = self.ground(position);
        // Asked at every point, so worked out once: the presets with anything
        // to show, and how far those things stand from their point.
        let mut spread = 0.0f64;
        let mut shown = HashSet::new();
        for guid in cover.guids() {
            for group in presets.get(guid).iter().flat_map(|preset| &preset.groups) {
                let layout = group.layout.and_then(|n| presets.layout(n));
                let wide = (layout.into_iter().flatten())
                    .map(|[x, y, _]| x.hypot(*y))
                    .fold(0.0, f64::max);
                let recipes = (group.objects.iter()).filter(|r| r.shows(min_level));
                for recipe in recipes {
                    spread = spread.max(recipe.placement.offset[1] + wide);
                    shown.insert(*guid);
                }
            }
        }
        let reach = distance + spread * std::f64::consts::SQRT_2;
        let cells = if shown.is_empty() {
            Vec::new()
        } else {
            self.cells_around(position, reach)
        };
        Some(cells.into_iter().flat_map(move |cell| {
            let plane = self.plane(cell);
            let mut out = Vec::new();
            for point in pattern() {
                let Some(offset) = plane.offset(point) else {
                    continue;
                };
                let at = plane.at(offset);
                // Cheap: the plane is off by the relief of a cell only.
                let across = sub(unit(at), unit(from)).map(|c| c * self.radius);
                if length(across) <= reach {
                    self.objects_at(presets, &shown, cell, point, at, min_level, &mut out);
                }
            }
            out.retain(|o: &SurfaceObject<'_>| length(sub(o.position, from)) <= distance);
            out
        }))
    }

    /// The things of one point. `shown` has the presets worth a look.
    #[allow(clippy::too_many_arguments)]
    fn objects_at<'a>(
        &'a self,
        presets: &'a ObjectPresets,
        shown: &HashSet<Guid>,
        cell: Cell,
        point: &PatternPoint,
        at: Vector,
        min_level: u8,
        out: &mut Vec<SurfaceObject<'a>>,
    ) {
        let Some(cover) = &self.cover else { return };
        let growing = self.growing(cover, at);
        let coast = self.sea.and(cover.coast(growing.kind[0]));
        if !(cover.choices(growing.kind).chain(coast)).any(|guid| shown.contains(guid)) {
            return;
        }
        let coast = coast.and_then(|guid| presets.get(guid));
        let seed = self.point_seed(cell, at, point.number);
        let spot = self.spot(cover, at, seed, growing);
        let coast = coast.filter(|_| spot.on_coast);
        // As many tries as there are presets to pick from.
        let (mut tries, mut tried) = (1, 0);
        while tried < tries {
            let (guid, count) = cover.pick(growing.kind, seed.wrapping_add(100 * tried));
            tries = count.map_or(tries, |count| count as u32);
            tried += 1;
            let preset = guid.and_then(|guid| presets.get(guid));
            if let Some((group, number)) = spot.group(preset, coast, self.rock_slope) {
                let layout = group.layout.and_then(|n| presets.layout(n));
                self.stand(group, layout.map(|l| (l, number)), &spot, min_level, out);
                return;
            }
        }
    }

    /// Of the ground at a point of it, measured over `step` metres.
    pub(crate) fn normal(&self, up: Vector, ground: Vector, step: f64) -> Vector {
        // One-sided, as the client does it.
        let [east, north] = around(up).map(|axis| {
            let there: Vector = std::array::from_fn(|i| ground[i] + axis[i] * step);
            sub(self.ground(there), ground)
        });
        unit(cross(north, east))
    }

    fn spot(&self, cover: &Cover, at: Vector, seed: u32, growing: Growing) -> Spot {
        let up = unit(at);
        let height = self.height(up);
        let on_coast = cover.on_coast(height);
        let ground = up.map(|c| c * (self.radius + height));
        let normal = self.normal(up, ground, SLOPE_STEP);
        let ice = self
            .sea
            .filter(|sea| sea.frozen && height <= sea.height + ICE_MARGIN);
        let height = ice.map_or(height, |sea| sea.height);
        Spot {
            seed,
            position: up.map(|c| c * (self.radius + height)),
            up,
            normal,
            slope: 1.0 - dot(normal, up),
            on_ice: ice.is_some(),
            over_sea: self.sea.map(|sea| height - sea.height),
            on_coast,
            growing,
        }
    }

    /// Put the things of a group around their point. `layout`: the fixed one it
    /// has, and the group's own number.
    fn stand<'a>(
        &self,
        group: &'a ObjectGroup,
        layout: Option<(&[Vector], u32)>,
        spot: &Spot,
        min_level: u8,
        out: &mut Vec<SurfaceObject<'a>>,
    ) {
        let mut number = 0;
        for recipe in &group.objects {
            for _ in 0..recipe.count {
                number += 1;
                let grows = recipe.placement.on_slope(spot.slope)
                    && spot.growing.within(recipe.placement.growth);
                if recipe.shows(min_level) && grows {
                    let roll = spot.seed.wrapping_add(number);
                    let place = layout.map(|(places, of_group)| {
                        let at = places[(number as usize - 1) % places.len()];
                        (if recipe.cluster { [0.0; 3] } else { at }, of_group)
                    });
                    let thing = self.stand_one(group, recipe, spot, roll, place);
                    out.extend(thing.filter(|o| !self.sites.is_clear(o.position)));
                }
            }
        }
    }

    fn stand_one<'a>(
        &self,
        group: &'a ObjectGroup,
        recipe: &'a ObjectRecipe,
        spot: &Spot,
        roll: u32,
        place: Option<(Vector, u32)>,
    ) -> Option<SurfaceObject<'a>> {
        let how = &recipe.placement;
        let turn = how.turn.to_radians();
        // In a fixed layout the group's number turns and raises what its own
        // does elsewhere.
        let common = place.map_or(roll, |(_, of_group)| of_group);
        let about_up = random(roll.wrapping_mul(0xD7)) * turn;
        let [about_up, own] = match place {
            _ if how.right_angles => [f64::from(common & 3) * std::f64::consts::FRAC_PI_2; 2],
            Some(_) => [about_up, random(common) * how.layout_turn.to_radians()],
            None => [about_up, random(roll) * turn],
        };
        let lean = if spot.on_ice { 0.0 } else { how.lean };
        let [low, high] = how.tilt;
        let up = if high > low {
            // Anywhere around, not only along the slope.
            let u = spot.up;
            let side = [u[2], -u[0], u[1]];
            let across = cross(u, side);
            let (sin, cos) = (random(roll) * std::f64::consts::TAU).sin_cos();
            let to = std::array::from_fn(|i| side[i] * cos + across[i] * sin);
            unit(blend(u, to, low + (high - low) * random((roll & 15) << 4)))
        } else {
            blend(spot.up, spot.normal, lean * (1.0 - how.face_slope))
        };
        let mut axes = upright(up, about_up);

        let mut position = spot.position;
        let raised = how.raise[0] + (how.raise[1] - how.raise[0]) * random(common);
        let mut raise = axes[2].map(|c| c * raised);
        if let Some((at, _)) = place {
            // The layout turns as a whole, and each thing once more in its place.
            // The raise counts here and again below: the client adds it twice.
            let all = upright(up, own);
            position = std::array::from_fn(|i| {
                let along: f64 = (0..3).map(|k| all[k][i] * at[k]).sum();
                position[i] + along + raise[i]
            });
            axes = upright(up, own + about_up);
        }
        if how.offset[1] > 0.0 || how.raise[1] != 0.0 {
            let [x, y] = [roll, roll.wrapping_add(3)].map(|at| {
                let r = random(at) * 2.0 - 1.0;
                let least = if r == 0.0 {
                    0.0
                } else {
                    r.signum() * how.offset[0]
                };
                least + (how.offset[1] - how.offset[0]) * r
            });
            position = std::array::from_fn(|i| position[i] + axes[0][i] * x + axes[1][i] * y);
        } else {
            raise = [0.0; 3];
        }
        let raised = |p: Vector| std::array::from_fn(|i| p[i] + raise[i]);
        if how.on_ground && !spot.on_ice {
            let dir = unit(raised(position));
            let height = self.height(dir);
            let over = self.sea.map(|sea: Sea| height - sea.height);
            if over.is_some_and(|o| o < group.heights[0] || o > group.heights[1]) {
                return None;
            }
            position = dir.map(|c| c * (self.radius + height));
        }
        position = raised(position);
        if let Some(sea) = self.sea.filter(|_| how.on_sea) {
            position = unit(position).map(|c| c * (self.radius + sea.height));
        }

        if how.any_way {
            let at = |by| random(roll.wrapping_add(by)) * turn;
            axes = tumbled([own, at(7), at(0x11)]);
        } else if how.face_slope > 0.0 {
            let angle = dot(spot.normal, axes[1]).atan2(dot(spot.normal, axes[0]));
            axes = upright(blend(spot.up, spot.normal, how.lean), angle);
        }
        if how.flips && roll & 1 == 1 {
            axes = upright(axes[2].map(|c| -c), own);
        }

        let [least, most] = recipe.scale;
        let climate = if how.climate_bias > 0.0 {
            f64::from(spot.growing.temperature) / 255.0
        } else {
            1.0 - f64::from(spot.growing.humidity) / 255.0
        };
        let most = most - how.climate_bias.abs() * climate * (most - least);
        Some(SurfaceObject {
            recipe,
            group,
            position,
            axes,
            scale: (least + (most - least) * random(roll)).min(most).max(least),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axes_are_right_handed_and_of_length_one() {
        let ups = [[0.0, 0.0, 1.0], [0.0, 0.0, -1.0], unit([1.0, -2.0, 0.5])];
        let all = (ups.into_iter().map(|up| upright(up, 1.2))).chain([tumbled([0.3, 1.0, -2.0])]);
        for [x, y, z] in all {
            for axis in [x, y, z] {
                assert!((length(axis) - 1.0).abs() < 1e-9);
            }
            assert!(length(sub(cross(x, y), z)) < 1e-9, "{x:?} {y:?} {z:?}");
        }
    }
}
