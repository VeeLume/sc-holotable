//! Where in a place loot stands: [`Lootables::spots`].

use std::collections::HashSet;

use sc_extract::{Guid, RecordCollection};
use sc_locations::{LocationInterior, Transform};
use serde::{Deserialize, Serialize};

use crate::{Lootables, Spawn};

/// A spot in a place where loot stands or can stand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LootSpot {
    /// What it is in the interior.
    pub at: SpotAt,
    /// Where, in the interior's frame.
    pub transform: Transform,
    /// The lootable, whose [`configs`](crate::Lootable::configs) the
    /// containers index.
    pub lootable: Guid,
    /// What can stand there, each with its chance: one of them at a time at
    /// a spawn point, which can stay empty; every config of a placed
    /// entity.
    pub containers: Vec<Spawn>,
}

/// What a [`LootSpot`] is in its [`LocationInterior`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SpotAt {
    /// One of the [`spawn_points`](LocationInterior::spawn_points), where
    /// the game spawns a container
    /// ([`LootConfig::container`](crate::LootConfig::container)).
    Point(usize),
    /// One of the [`entities`](LocationInterior::entities), which holds loot
    /// itself and is always there.
    Entity(usize),
}

impl Lootables {
    /// Every spot of an interior where loot stands or can stand: the points
    /// whose area spawns loot containers there, and the lootable entities
    /// placed in it.
    ///
    /// What a point spawns is the slot config of the nearest container
    /// around it that has one; when that is a root, its
    /// [`slots`](sc_locations::InteriorRoot::slots) must be set
    /// ([`LootPlacements::around`](crate::LootPlacements::around) shows
    /// how). The loot in a container is that of its config, under the
    /// themes its place adds ([`config_at`](Self::config_at)).
    ///
    /// The positions and odds are read from the game's files and its client
    /// code, not measured in the running game.
    pub fn spots(&self, interior: &LocationInterior) -> Vec<LootSpot> {
        // The nearest container with a slot config; parents come first.
        let mut areas: Vec<Option<usize>> = Vec::with_capacity(interior.containers.len());
        for (i, c) in interior.containers.iter().enumerate() {
            let above = c.parent.and_then(|p| areas[p]);
            areas.push(c.slots.map(|_| i).or(above));
        }
        // An area uses its tag points only without cooked ones.
        let cooked: HashSet<usize> = (interior.spawn_points.iter())
            .filter(|p| p.point.cooked)
            .filter_map(|p| areas[p.container])
            .collect();
        let points = interior.spawn_points.iter().enumerate();
        let points = points.filter_map(|(i, p)| {
            let area = areas[p.container]?;
            if !p.point.cooked && cooked.contains(&area) {
                return None;
            }
            let lootable = interior.containers[area].slots?;
            let containers = self.get(&lootable)?.spawns(&p.point.tags).containers;
            (!containers.is_empty()).then_some(LootSpot {
                at: SpotAt::Point(i),
                transform: p.point.transform,
                lootable,
                containers,
            })
        });
        let entities = interior.entities.iter().enumerate();
        let entities = entities.filter_map(|(i, e)| {
            let class = e.class?;
            let configs = self.get(&class)?.configs.len();
            Some(LootSpot {
                at: SpotAt::Entity(i),
                transform: e.transform,
                lootable: class,
                containers: (0..configs)
                    .map(|config| Spawn {
                        config,
                        chance: 1.0,
                    })
                    .collect(),
            })
        });
        points.chain(entities).collect()
    }
}

#[cfg(test)]
mod tests {
    use sc_locations::{IDENTITY, InteriorContainer, InteriorSpawnPoint, SpawnPoint};

    use super::*;
    use crate::{LootConfig, Lootable, LootableKind, SlotWeights};

    /// A point belongs to the nearest container with a slot config, and one
    /// with cooked points does not use its tag points.
    #[test]
    fn a_point_takes_the_slots_around_it() {
        let id = |n: u8| -> Guid {
            format!("{n:08x}-0000-0000-0000-000000000000")
                .parse()
                .unwrap()
        };
        let container = |parent, slots| InteriorContainer {
            socpak: None,
            name: String::new(),
            entity: None,
            slots,
            parent,
            transform: IDENTITY,
        };
        let point = |container, cooked| InteriorSpawnPoint {
            container,
            point: SpawnPoint {
                tags: Vec::new(),
                cooked,
                preview: None,
                transform: IDENTITY,
            },
        };
        let interior = LocationInterior {
            containers: vec![
                container(None, Some(id(1))),
                container(Some(0), None),
                container(Some(1), Some(id(2))),
                container(Some(0), Some(id(3))),
                container(None, None),
            ],
            spawn_points: vec![
                point(1, true),
                point(1, false),
                point(2, false),
                // Its slot config has no loot, and the last is in no area.
                point(3, true),
                point(4, true),
            ],
            ..Default::default()
        };
        let mut lootables = Lootables::new();
        for n in [1, 2] {
            let config = LootConfig {
                slot: Some(SlotWeights {
                    weight: 1.0,
                    initial: 0.5,
                    fits: None,
                }),
                ..crate::tests::config()
            };
            lootables.by_guid.insert(
                id(n),
                Lootable {
                    kind: LootableKind::Harvestable,
                    configs: vec![config],
                    entries: Vec::new(),
                    other_slots: Vec::new(),
                },
            );
        }
        let spots = lootables.spots(&interior);
        let found: Vec<_> = spots.iter().map(|s| (s.at, s.lootable)).collect();
        assert_eq!(
            found,
            [(SpotAt::Point(0), id(1)), (SpotAt::Point(2), id(2))]
        );
        assert_eq!(spots[0].containers[0].chance, 0.5);
    }
}
