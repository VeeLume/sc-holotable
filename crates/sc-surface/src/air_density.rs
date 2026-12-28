//! How dense the air of a planet or moon is, by height.

use sc_extract::object_container::XmlNode;
use sc_extract::{AssetSource, Error, Guid, RecordStore, Result};
use sc_locations::Body;
use serde::{Deserialize, Serialize};

use crate::ecosystem::Ecosystems;
use crate::entity::{component, entities_of, number};
use crate::planet::Planet;
use crate::surface::lowest_ground;

/// The class of the entity a planet or moon is.
const PLANET: &str = "091a3431-4336-4724-b520-ea422ddb3382";
/// Its `Atmosphere.PressureLinearFalloffInterpolation`, for the bodies that
/// name none of their own.
const LINEAR_SHARE: f64 = 0.5;
/// The pressure the exponential part has fallen to where the air ends, atm.
const TOP_PRESSURE: f64 = 1e-4;
/// The farthest from the radius heights can count from, m.
const FARTHEST_ZERO: f64 = 12_000.0;
/// One atmosphere, Pa.
const ATMOSPHERE: f64 = 101_325.0;
/// Gas constant of air over its molar mass, J/(kg K). The client uses it
/// whatever a body's air is made of.
const AIR_CONSTANT: f64 = 287.05;

/// How dense the air of one planet or moon is at any height.
///
/// It is what slows a ship and takes away its thrust. A lookup costs one
/// exponential, so it can be asked for every frame.
///
/// # The rule
///
/// As the client computes it (LIVE 5.0). With `h` the height over
/// [`zero`](Self::zero), `P` the pressure there in atm, `T` the temperature
/// in K, `top` the height the air ends at and `f` the body's linear share:
///
/// ```text
/// pressure(h) = P * ((1 - f) * exp(-h / H) + f * P * (1 - h / top))
/// H           = top / ln(P / 0.0001)
/// density(h)  = pressure(h) * 101325 / (287.05 * T)
/// ```
///
/// The second `P` is the client's, not a slip: air thicker than one
/// atmosphere is thicker still at zero. `f` is 0.5, but 0 on ArcCorp, Nyx I
/// and gas giants.
///
/// `zero` is the radius on a body with a sea. On the others, most moons, it
/// is the lowest ground: the lowest that the body's height map and the relief
/// of its ecosystems go in any one cell. ArcCorp and gas giants have no such
/// map and count from the radius, which is an assumption.
///
/// # How good it is
///
/// Against densities the game itself reports, from 2 km up to the top of the
/// air: within 0.02 kg/m³ everywhere, and typically within 0.2 %, on Hurston,
/// Pyro II, Pyro III and Pyro VI, which all have a sea. On Nyx I the game has
/// 15 % less than this at every height, and why is not known.
///
/// No body without a sea was compared on 5.0. An older build had a simpler
/// rule there, without the linear part, and heights counted from 2.0 km below
/// the radius on Aberdeen, Cellin and Wala. By the 5.0 rule that is still so
/// on Wala, but on Aberdeen and Cellin it is 40 m and 30 m, which makes
/// their air denser than the older build had it.
///
/// ```no_run
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// # let assets = sc_extract::AssetSource::from_install(&sc_discovery::discover_primary()?)?;
/// # let datacore: sc_extract::Datacore = todo!();
/// # let body: sc_locations::Body = todo!();
/// use sc_surface::{AirDensity, Ecosystems};
///
/// let ecosystems = Ecosystems::build(&assets)?;
/// if let Some(air) = AirDensity::read(&assets, datacore.records(), &ecosystems, &body)? {
///     // Height over the radius: a position's distance from the centre less that.
///     println!("{} kg/m³ at 5 km", air.at(5_000.0));
/// }
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AirDensity {
    /// Where the air's height counts from, over the radius, m: 0 on a body
    /// with a sea, else its lowest ground, which is mostly below the radius.
    pub zero: f64,
    /// How far over [`zero`](Self::zero) the air ends, m; the number is
    /// [`Air::height`](crate::Air::height).
    pub top: f64,
    /// Of the part that falls exponentially, at zero, kg/m³.
    exponential: f64,
    /// The height it thins to 1/e over, m.
    scale_height: f64,
    /// Of the part that falls evenly to nothing at the top, at zero, kg/m³.
    linear: f64,
}

impl AirDensity {
    /// The air of `body`; `None` when it has none.
    pub fn read(
        assets: &AssetSource,
        store: &RecordStore,
        ecosystems: &Ecosystems,
        body: &Body,
    ) -> Result<Option<Self>> {
        let Some(planet) = Planet::read(assets, body)? else {
            return Ok(None);
        };
        let Some(air) = &planet.air else {
            return Ok(None);
        };
        let class: Guid = PLANET.parse().expect("a GUID");
        let entities = entities_of(assets, &body.container, class)?;
        let Some((entity, state)) = entities.iter().find_map(|e| Some((e, state_of(e)?))) else {
            return Ok(None);
        };
        let [pressure, temperature] = pressure_and_temperature(state, store).ok_or_else(|| {
            Error::Planet(format!("{}: its air has no known state", body.container))
        })?;
        let linear_share = if planet.general.sphere.gas_giant {
            // `BUG-507310 hack`, on by default.
            0.0
        } else {
            component(entity, "PlanetAtmosphereParams")
                .and_then(|a| number(a, "PressureLinearFalloffInterpolation"))
                .unwrap_or(LINEAR_SHARE)
        };
        let zero = if planet.ocean.general.enabled {
            0.0
        } else {
            lowest_ground(assets, ecosystems, body, &planet)?
                .unwrap_or(0.0)
                .clamp(-FARTHEST_ZERO, FARTHEST_ZERO)
        };
        Ok(Self::new(pressure, temperature, air.top(), linear_share)
            .map(|air| Self { zero, ..air }))
    }

    /// From the pressure, atm, and temperature, K, at a zero height that is
    /// the radius.
    fn new(pressure: f64, temperature: f64, top: f64, linear_share: f64) -> Option<Self> {
        let scale_height = top / (pressure / TOP_PRESSURE).ln();
        if !(scale_height > 0.0 && scale_height.is_finite() && temperature > 0.0) {
            return None;
        }
        let ground = pressure * ATMOSPHERE / (AIR_CONSTANT * temperature);
        Some(Self {
            zero: 0.0,
            top,
            exponential: ground * (1.0 - linear_share),
            scale_height,
            linear: ground * linear_share * pressure,
        })
    }

    /// The density at a height over the body's radius, kg/m³: nothing over
    /// the [`top`](Self::top), and below [`zero`](Self::zero) what it is
    /// there.
    pub fn at(&self, height: f64) -> f64 {
        let height = (height - self.zero).max(0.0);
        if height > self.top {
            return 0.0;
        }
        self.exponential * (-height / self.scale_height).exp()
            + self.linear * (1.0 - height / self.top)
    }
}

/// What a body's entity says its air is like.
fn state_of(entity: &XmlNode) -> Option<&XmlNode> {
    let air = component(entity, "SEntityComponentAtmosphereContainerParams")?;
    air.children_named("state").next()
}

/// Either named there or in the record it points to.
fn pressure_and_temperature(state: &XmlNode, store: &RecordStore) -> Option<[f64; 2]> {
    let Some(template) = state.attr("stateTemplate") else {
        return Some([number(state, "pressure")?, number(state, "temperature")?]);
    };
    let pools = &store.pools;
    let template = (store.records.multi_feature.atmosphere_state_template)
        .get(&template.parse().ok()?)?
        .get(pools)?;
    let state = template.state?.get(pools)?;
    Some([state.pressure.into(), state.temperature.into()])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn density_is_what_the_game_reports() {
        // Pyro VI, by km.
        let air = AirDensity::new(1.13, 140.15, 32_000.0, 0.5).expect("air");
        for (km, seen) in [
            (4.0, 1.8502),
            (12.0, 1.0489),
            (20.0, 0.6062),
            (30.0, 0.1003),
        ] {
            let got = air.at(km * 1000.0);
            assert!((got - seen).abs() < 0.01, "{km} km: {got}, not {seen}");
        }
    }

    #[test]
    fn air_ends_at_its_top_and_at_the_radius() {
        let air = AirDensity::new(1.0, 288.0, 50_000.0, 0.5).expect("air");
        assert_eq!(air.at(50_001.0), 0.0);
        assert!(air.at(50_000.0) < 1e-4);
        assert_eq!(air.at(-300.0), air.at(0.0));
        assert!((air.at(0.0) - 1.2256).abs() < 1e-3);
    }

    #[test]
    fn heights_count_from_zero() {
        let sea = AirDensity::new(0.5, 250.0, 20_000.0, 0.5).expect("air");
        let moon = AirDensity {
            zero: -2_000.0,
            ..sea
        };
        assert_eq!(moon.at(1_000.0), sea.at(3_000.0));
        assert_eq!(moon.at(-2_500.0), sea.at(0.0));
        assert_eq!(moon.at(18_001.0), 0.0);
    }

    #[test]
    fn no_pressure_is_no_air() {
        assert_eq!(AirDensity::new(0.0, 288.0, 50_000.0, 0.5), None);
        assert_eq!(AirDensity::new(1.0, 288.0, 0.0, 0.5), None);
    }
}
