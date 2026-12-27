//! Where the deposits of a planet or moon are.
//!
//! The client decides this by a roll that depends on nothing but the game
//! files and one number of the shard: the entity id the planet has there. So
//! it can be repeated for a shard whose log one has, without having been
//! there. The rule is read from the client (LIVE 5.0).
//!
//! ```no_run
//! # fn deposits(
//! #     surface: &sc_surface::Surface,
//! #     object_presets: &sc_surface::ObjectPresets,
//! #     provider: &sc_gathering::Provider,
//! # ) -> Option<()> {
//! use sc_prospects::Prospects;
//!
//! // `surface` was read with ground types, `provider` is the one
//! // `sc_gathering::ProviderLocations::ground_provider` names for the body.
//! let prospects = Prospects::build(surface, provider, object_presets)?;
//! // Game.log: Planet 'pyro2' (entity 990425190437)
//! let here = [373_539.8, -262_716.0, -269_591.4];
//! for p in prospects.near(990_425_190_437, here, 5_000.0) {
//!     println!("{:?} at {:?}", p.element.harvestable, p.point.position);
//!     // sc_mining::Composition::roll_rock says what this one holds.
//!     let first_rock = p.rock(0);
//! }
//! # Some(())
//! # }
//! ```
//!
//! # What it does not say
//!
//! - Whether a rock is still there, or was mined.
//! - Whether it can be reached: one deposit visited is inside a boulder.
//! - Where each rock stands. The [point](sc_surface::OrePoint) is the
//!   middle: ship rocks lie up to some 200 m from it, vehicle rocks some 10 m.
//! - How many rocks there are, only the range ([`Prospect::rocks`]).
//! - Anything about Nyx I, whose planet format places ore by another rule, or
//!   about asteroids and caves.
//!
//! # Accuracy
//!
//! All three deposits calculated around one place on Pyro II before a visit
//! were there, and one found by chance on another shard is where the library
//! puts it. No other body has been checked in the game.

use std::collections::HashMap;

use sc_extract::{Guid, RecordCollection};
use sc_gathering::{GatherableElement, GroundArea, Provider, ProviderGroup};
use sc_mining::RockSeed;
use sc_surface::{ObjectPresets, OrePoint, Surface};
use tracing::warn;

/// The area the chances of a provider are per, m².
const CHANCE_AREA: f64 = 1_500_000.0;

/// What one body can carry where, ready to roll for any shard.
pub struct Prospects<'a> {
    surface: &'a Surface,
    /// The ground outside every area.
    elsewhere: Vec<Candidate<'a>>,
    areas: Vec<Vec<Candidate<'a>>>,
    /// Index into `areas`, by object preset.
    by_objects: HashMap<Guid, usize>,
}

/// A deposit: something a provider spawns, at a place.
#[derive(Debug, Clone, Copy)]
pub struct Prospect<'a> {
    /// The place, in the body's frame.
    pub point: OrePoint,
    /// What it is: ore, but also plants and wrecks. `element.deposit` is only
    /// there for what is mined.
    pub element: &'a GatherableElement,
    /// The group `element` is from; its `mode` tells what gathers it.
    pub group: &'a ProviderGroup,
    /// The planet's entity id it was rolled for.
    pub planet: u64,
}

impl Prospect<'_> {
    /// Rock `index` of the deposit, from 0, to roll what it holds
    /// (`sc_mining::Composition::roll_rock`).
    pub fn rock(&self, index: u32) -> RockSeed {
        RockSeed::on_surface(self.point.seed, index, self.planet)
    }

    /// The fewest and the most rocks it can have.
    pub fn rocks(&self) -> (i32, i32) {
        match &self.element.cluster {
            Some(c) if c.probability_of_clustering >= 100.0 => (c.min_size(), c.max_size()),
            Some(c) => (1, c.max_size().max(1)),
            None => (1, 1),
        }
    }
}

/// An entry of the provider with its chance, in percent per [`CHANCE_AREA`].
struct Candidate<'a> {
    group: &'a ProviderGroup,
    element: &'a GatherableElement,
    chance: f64,
}

impl<'a> Prospects<'a> {
    /// Join a body's ground with its provider
    /// ([`ProviderLocations::ground_provider`](sc_gathering::ProviderLocations::ground_provider)).
    ///
    /// `None` on Nyx I, and when the provider has areas but `surface` was
    /// not read with ground types
    /// ([`Surface::read_with_ground_types`]).
    pub fn build(
        surface: &'a Surface,
        provider: &'a Provider,
        object_presets: &ObjectPresets,
    ) -> Option<Self> {
        // Neither depends on where one asks.
        let _ = surface.ore_points([1.0, 0.0, 0.0], 0.0)?;
        if !provider.areas.is_empty() {
            surface.ground_type([1.0, 0.0, 0.0])?;
        }
        let by_path: HashMap<&str, Guid> = (object_presets.values())
            .map(|p| (p.path.as_str(), p.guid))
            .collect();
        let mut by_objects = HashMap::new();
        for (index, area) in provider.areas.iter().enumerate() {
            for path in &area.object_presets {
                match by_path.get(path.as_str()) {
                    Some(guid) => {
                        by_objects.entry(*guid).or_insert(index);
                    }
                    None => warn!(provider = %provider.guid, path, "no such object preset"),
                }
            }
        }
        Some(Self {
            surface,
            elsewhere: candidates(provider, None),
            areas: (provider.areas.iter())
                .map(|area| candidates(provider, Some(area)))
                .collect(),
            by_objects,
        })
    }

    /// The deposits within `distance` metres of a position in the body's
    /// frame, measured from the ground below it, in no order.
    ///
    /// `planet` is the entity id the body has on the shard, from the game
    /// log: `Planet 'pyro2' (entity 990425190437)`. It stays the same on a
    /// shard, and is another on every other one. Use the log of a session on
    /// the build the surface was read from.
    ///
    /// Costs up to 0.1 ms per cell of 600 m, so 0.1 to 0.3 s for 20 km.
    pub fn near(
        &self,
        planet: u64,
        position: [f64; 3],
        distance: f64,
    ) -> impl Iterator<Item = Prospect<'a>> + '_ {
        (self.surface.ore_points(position, distance))
            .into_iter()
            .flatten()
            .filter_map(move |point| {
                let list = self.candidates_at(&point);
                let chances: Vec<f64> = list.iter().map(|c| c.chance).collect();
                let won = &list[roll(point.seed, planet, &chances, cells(point.cell_area))?];
                Some(Prospect {
                    point,
                    element: won.element,
                    group: won.group,
                    planet,
                })
            })
    }

    fn candidates_at(&self, point: &OrePoint) -> &[Candidate<'a>] {
        if self.by_objects.is_empty() {
            return &self.elsewhere;
        }
        (self.surface.ground_type(point.position))
            .and_then(|ground| self.by_objects.get(&ground.objects?))
            .map_or(&self.elsewhere, |&index| &self.areas[index])
    }
}

/// How many cells share a chance.
fn cells(cell_area: f64) -> f64 {
    (CHANCE_AREA / cell_area).round().max(1.0)
}

/// Everything the provider spawns, in the order the client rolls it.
fn candidates<'a>(provider: &'a Provider, area: Option<&GroundArea>) -> Vec<Candidate<'a>> {
    let mut out: Vec<Candidate> = (provider.groups.iter())
        .flat_map(|group| group.elements.iter().map(move |element| (group, element)))
        .map(|(group, element)| {
            let size = element.cluster.as_ref().map_or(1.0, |c| c.average_size());
            let factor = area.map_or(1.0, |a| a.factor_of(element));
            let chance = element.share * group.group_probability * factor / size;
            Candidate {
                group,
                element,
                chance: f64::from(chance),
            }
        })
        .collect();
    // By entity class. Its GUID as text sorts as the client's does.
    out.sort_by_key(|c| c.element.entity_class.map(|g| g.to_string()));
    out
}

/// The client's roll for one point: which of the candidates wins it, if any.
fn roll(seed: u32, planet: u64, chances: &[f64], cells: f64) -> Option<usize> {
    let start = seed
        ^ (planet as u32)
            .wrapping_add(0x9E37_79B9)
            .wrapping_add(seed << 6)
            .wrapping_add(seed >> 2);
    let mut state = u64::from(start);
    let mut next = || {
        state = state.wrapping_mul(0x34_3FD).wrapping_add(0x26_9EC3);
        (state >> 16) as u32
    };
    let count = u32::try_from(chances.len()).ok().filter(|n| *n > 0)?;
    let first = next() % count;
    (0..count)
        .map(|i| ((first + i) % count) as usize)
        .find(|&i| chances[i] / cells > f64::from(next()) / 2f64.powi(32) * 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roll_follows_the_chances() {
        let chances = [30.0, 0.0, 10.0];
        let mut won = [0; 4];
        for seed in 0..100_000u32 {
            let seed = seed.wrapping_mul(0x9E37_79B9);
            won[roll(seed, 990_425_190_437, &chances, 2.0).unwrap_or(3)] += 1;
        }
        // 15 % and 5 %, each a little less for the times the other came first.
        assert!((14_300..15_000).contains(&won[0]), "{won:?}");
        assert_eq!(won[1], 0);
        assert!((4_400..5_000).contains(&won[2]), "{won:?}");
    }

    #[test]
    fn nothing_to_roll() {
        assert_eq!(roll(1, 2, &[], 4.0), None);
        assert_eq!(roll(1, 2, &[0.0], 4.0), None);
        assert_eq!(roll(1, 2, &[1e9], 4.0), Some(0));
    }

    #[test]
    fn chances_are_per_four_cells() {
        assert_eq!(cells(360_000.0), 4.0);
        assert_eq!(cells(133_794.9), 11.0);
    }
}
