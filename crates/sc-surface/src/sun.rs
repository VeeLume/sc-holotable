//! The suns of the star systems.

use std::collections::{HashMap, HashSet};

use sc_extract::{AssetSource, Guid, RecordCollection, Result};
use sc_locations::{Bodies, ObjectContainers};
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use crate::entity::{component, entities_of, number, position};

/// The entity class `SunLight`.
const SUN_LIGHT: &str = "b11260c2-f9a4-41bb-93c8-03ccd63eb574";

/// The sun of one system: the light on all its planets and moons.
///
/// Everything lit by it takes its colour: the ground, what stands on it, and
/// the light [`Air`](crate::Air) scatters. Pyro's is reddish, and its ground
/// looks far too pale in white light.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sun {
    /// The system, as [`Body::system`](sc_locations::Body::system): the star
    /// of the star map.
    pub system: Guid,
    /// The star's object container, normalized. The game's
    /// [`ColorFilters`](crate::ColorFilters) for the whole system are in it.
    pub container: String,
    /// Colour of its light, sRGB; multiply in linear light.
    pub color: [u8; 3],
    /// Centre, system-global, m, like
    /// [`Body::position`](sc_locations::Body::position). Stanton's is not at
    /// the origin.
    pub position: [f64; 3],
    /// Of the star, m.
    pub radius: f64,
}

/// The sun of every system, by [`Body::system`](sc_locations::Body::system).
///
/// How bright they are is not in it: the files hold a strength for four
/// distances, and the game sets its exposure by what the camera sees.
///
/// ```no_run
/// use sc_extract::{AssetConfig, AssetData, AssetSource, Datacore, RecordCollection};
/// use sc_locations::{Bodies, Locations};
/// use sc_surface::Suns;
///
/// let install = sc_discovery::discover_primary()?;
/// let assets = AssetSource::from_install(&install)?;
/// let data = AssetData::extract(&assets, &AssetConfig::standard())?;
/// let datacore = Datacore::parse(&assets, &data)?;
/// let bodies = Bodies::build(&assets, &Locations::build(datacore.records()))?;
/// let suns = Suns::build(&assets, &bodies)?;
/// for body in bodies.values() {
///     if let Some(sun) = body.system.and_then(|s| suns.get(&s)) {
///         let to_sun = [0, 1, 2].map(|i| sun.position[i] - body.position[i]);
///         println!("{} is lit in {:?} from {to_sun:?}", body.short_id(), sun.color);
///     }
/// }
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Suns {
    by_system: HashMap<Guid, Sun>,
}

impl Suns {
    pub fn new() -> Self {
        Self::default()
    }

    /// Read the sun of every system that `bodies` are in. Empty for a
    /// snapshot-backed [`AssetSource`].
    pub fn build(assets: &AssetSource, bodies: &Bodies) -> Result<Self> {
        let class: Guid = SUN_LIGHT.parse().expect("a GUID");
        let graph = ObjectContainers::systems(assets, 0)?;
        let systems: HashSet<Guid> = bodies.values().filter_map(|b| b.system).collect();
        let mut out = Self::new();
        for system in systems {
            let star = (graph.placements_of(system).iter()).find_map(|&id| {
                let container = graph.get(id).nested_socpak()?;
                // One at the origin has no position written.
                let at = graph.global_position(id).unwrap_or_default();
                Some((container, at, graph.get(id)))
            });
            let Some((container, at, star)) = star else {
                warn!(%system, "a system without its star's container");
                continue;
            };
            let lights = entities_of(assets, container, class)?;
            let light = lights.first().and_then(|light| {
                let params = component(light, "SunLightComponentParams")?;
                Some((params, position(light)))
            });
            let Some((params, from)) = light else {
                warn!(container, "a star without light");
                continue;
            };
            let from = turned(star.rotation(), from);
            let color = params.children_named("lightColor").next();
            // Files leave out what is as the class has it: white.
            let channel = |key| color.and_then(|c| number(c, key)).unwrap_or(255.0) as u8;
            out.insert(Sun {
                system,
                container: container.to_string(),
                color: ["r", "g", "b"].map(channel),
                position: [0, 1, 2].map(|i| at[i] + from[i]),
                radius: number(params, "radius").unwrap_or(300_000.0),
            });
        }
        info!(suns = out.len(), "built suns");
        Ok(out)
    }

    /// Insert or replace a sun.
    pub fn insert(&mut self, sun: Sun) {
        self.by_system.insert(sun.system, sun);
    }
}

impl RecordCollection for Suns {
    type Item = Sun;

    fn get(&self, guid: &Guid) -> Option<&Sun> {
        self.by_system.get(guid)
    }

    fn len(&self) -> usize {
        self.by_system.len()
    }

    fn iter(&self) -> impl Iterator<Item = (&Guid, &Sun)> + '_ {
        self.by_system.iter()
    }
}

/// `v` turned by the unit quaternion `(w, x, y, z)`.
fn turned(by: Option<[f64; 4]>, v: [f64; 3]) -> [f64; 3] {
    let Some([w, x, y, z]) = by else { return v };
    let axis = [x, y, z];
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let once = cross(axis, v).map(|c| 2.0 * c);
    let twice = cross(axis, once);
    [0, 1, 2].map(|i| v[i] + w * once[i] + twice[i])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quarter_turn_about_z_takes_x_to_y() {
        let half = std::f64::consts::FRAC_1_SQRT_2;
        let at = turned(Some([half, 0.0, 0.0, half]), [2.0, 0.0, 1.0]);
        assert!(
            (at[0].abs() + (at[1] - 2.0).abs() + (at[2] - 1.0).abs()) < 1e-12,
            "{at:?}"
        );
        assert_eq!(turned(None, [1.0, 2.0, 3.0]), [1.0, 2.0, 3.0]);
    }
}
