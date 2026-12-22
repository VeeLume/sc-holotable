//! Where lootables sit in the world: the object containers (socpaks) that
//! place them, and the star-map places those belong to.
//!
//! A socpak's `entdata` entity places a lootable in one of two ways (LIVE
//! 4.10, `placement_probe`):
//! - its `EntityClassGUID` is a lootable entity (corpses, lootable
//!   carryables, a few placed NPCs);
//! - a `looseSubConfigBase` in it names a harvestable slot config
//!   (`multiConfigRef` / `subConfigRef`): a container (weapon rack, crate,
//!   locker) whose slots spawn loot, or an area.
//!
//! An area nests an object container and carries a slot preset. The client
//! takes the spawn points cooked into the containers in there, or without
//! any the tag points, and spawns at each the preset entry its tags pick ([`Lootable::entry_for`](crate::Lootable::entry_for)), so the
//! same room holds other loot under another preset. A point belongs to the
//! nearest area above it.
//!
//! Where a socpak belongs comes from [`ObjectContainers::places_of`]: the
//! nearest named place up its containment chain, which for modular content
//! (outposts, caves) is usually the planet or moon, not the outpost. A
//! socpak no placement includes belongs nowhere: on LIVE 4.10 that is event
//! and mission content (Siege of Orison, the Fleet Week platforms, hijacked
//! ships, derelicts spawned for missions) and the underground facility
//! layouts (`loc/mod/ugf`), whose placement was not found. NPC actors
//! mostly spawn rather than being placed. The DCB itself names almost none
//! of this (`where_dig`).
//!
//! [`LootPlacements::cook`] needs a **live** p4k; the join
//! ([`LootPlacements::compose`]) is unit-tested.

use std::collections::HashMap;

use sc_extract::object_container::XmlNode;
use sc_extract::{AssetSource, Guid, RecordCollection, Result};
use sc_locations::{ObjectContainers, PlacementId, normalize_socpak_path};
use serde::{Deserialize, Serialize};
use tracing::info;

use crate::Lootables;

/// The farthest a [`Near`] place is reported, m. On LIVE 5.0 the loot of an
/// outpost's own structures sits within about 600 m of it, and what stands
/// by itself up to here is still "near" it; most of the rest is over 50 km
/// from any named place.
pub const NEAR_RANGE: f64 = 10_000.0;

/// The tag `Harvestable/SpawnPoint`: what the client collects in an area
/// (`FUN_1441320f0`).
const SPAWN_POINT: &str = "4ba81e75-67ac-4237-918e-4c45d81c91fc";

/// The named place nearest to loot that itself only belongs to a planet or
/// moon (LIVE 5.0: always an outpost). It is a matter of distance, not a
/// link in the data: under about 600 m the loot is part of the outpost,
/// farther out it is something else near it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Near {
    /// The nearest `StarMapObject` on the same body.
    pub place: Guid,
    /// The planet or moon, as in [`LootPlacement::places`].
    pub body: Guid,
    /// Straight-line distance from the structure holding the loot to the
    /// place, m, at most [`NEAR_RANGE`].
    pub distance: f64,
    /// How many of the loot entities counted at `body` this is.
    pub count: usize,
}

/// Merge equal entries, nearest first.
pub(crate) fn merge_near(mut near: Vec<Near>) -> Vec<Near> {
    near.sort_by(|a, b| {
        (a.distance.total_cmp(&b.distance))
            .then_with(|| a.place.to_string().cmp(&b.place.to_string()))
            .then_with(|| a.body.to_string().cmp(&b.body.to_string()))
    });
    near.dedup_by(|b, a| {
        let same = a.place == b.place && a.body == b.body && a.distance == b.distance;
        if same {
            a.count += b.count;
        }
        same
    });
    near
}

/// How a [`LootPlacement`] places its lootable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Placed {
    /// An entity of the lootable's own class.
    Entity,
    /// An entity (of class `entity`, when it names one) whose harvestable
    /// slots use the lootable config.
    Container { entity: Option<Guid> },
    /// Tag points inside an area (an entity of class `entity` that nests an
    /// object container and carries the lootable, a slot preset) that spawn
    /// one entry of it: `entry` indexes [`Lootable::entries`](crate::Lootable::entries), `None` is the
    /// preset's default config.
    Points {
        entity: Option<Guid>,
        entry: Option<usize>,
    },
}

/// What one entity of a socpak contributes to [`LootPlacements::compose`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// It places a lootable by itself.
    Lootable(Guid, Placed),
    /// It is an area: it nests an object container and carries a preset for
    /// the tag points in there.
    Area {
        /// Its `EntityCryGUID` ([`Placement::entity_guid`]).
        ///
        /// [`Placement::entity_guid`]: sc_locations::Placement::entity_guid
        id: String,
        /// Its class.
        entity: Option<Guid>,
        /// The slot preset.
        preset: Guid,
    },
    /// It is a spawn point with these tags: a tag point (tagged
    /// `Harvestable/SpawnPoint`), or one of the socpak's `cooked` list
    /// (its member `metadata/entitycomponentslotspawnpoint.xml`; 5.0's rooms
    /// use it). No socpak of LIVE 5.0 has both.
    Point { tags: Vec<Guid>, cooked: bool },
}

/// One socpak's placements of a lootable.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LootPlacement {
    /// The socpak (normalized path).
    pub socpak: String,
    pub placed: Placed,
    /// How many entities of the socpak place it so; for
    /// [`Placed::Points`], how many points under its areas do.
    pub count: usize,
    /// The `StarMapObject`s the socpak belongs to, each with how many times
    /// the socpak is realized there ([`ObjectContainers::places_of`]);
    /// empty when nothing includes it.
    pub places: Vec<(Guid, usize)>,
    /// The named places near its realizations on a planet or moon, nearest
    /// first; a realization with none within [`NEAR_RANGE`] has no entry.
    #[serde(default)]
    pub near: Vec<Near>,
}

impl LootPlacement {
    /// How many entities place the lootable at `place`: [`count`](Self::count)
    /// times the socpak's realizations there.
    pub fn at(&self, place: &Guid) -> usize {
        self.places
            .iter()
            .find(|(p, _)| p == place)
            .map_or(0, |(_, n)| n * self.count)
    }
}

/// Every lootable's placements, keyed by the lootable's GUID.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LootPlacements {
    by_lootable: HashMap<Guid, Vec<LootPlacement>>,
    /// `StarMapObject` → the lootables placed there.
    by_place: HashMap<Guid, Vec<Guid>>,
}

impl LootPlacements {
    /// The empty collection.
    pub fn new() -> Self {
        Self::default()
    }

    /// Walk every object container in the p4k and record the entities that
    /// place one of `lootables`. Empty for a snapshot-backed source.
    pub fn cook(assets: &AssetSource, lootables: &Lootables) -> Result<Self> {
        let roots: Vec<String> = assets
            .find(|n| n.to_ascii_lowercase().ends_with(".socpak"))
            .map(|e| normalize_socpak_path(e.name))
            .collect();
        let (containers, hits) = ObjectContainers::walk(assets, &roots, |_, member, root| {
            placements_in(member, root, lootables)
        })?;
        let placements = Self::compose(&containers, &hits, lootables);
        info!(
            lootables = placements.len(),
            places = placements.by_place.len(),
            "loot placements cooked"
        );
        Ok(placements)
    }

    /// Pure join: what each socpak (normalized path) places ⊕ the placement
    /// graph ⇒ placements with their places.
    pub fn compose(
        containers: &ObjectContainers,
        hits: &HashMap<String, Vec<Found>>,
        lootables: &Lootables,
    ) -> Self {
        let mut counts: HashMap<(Guid, String, Placed), usize> = HashMap::new();
        for (socpak, list) in hits {
            for found in list {
                if let Found::Lootable(lootable, placed) = found {
                    *counts
                        .entry((*lootable, socpak.clone(), *placed))
                        .or_default() += 1;
                }
            }
        }
        count_points(containers, hits, lootables, &mut counts);
        let mut out = Self::default();
        let by_body = containers.places_by_body();
        // Socpak → its places and, per realization, what is near.
        type At = (Vec<(Guid, usize)>, Vec<Near>);
        let mut places_of: HashMap<String, At> = HashMap::new();
        for ((lootable, socpak, placed), count) in counts {
            let (places, mut near) = places_of
                .entry(socpak.clone())
                .or_insert_with(|| {
                    let near = near_sites(containers, &socpak, &by_body);
                    (containers.places_of(&socpak), near)
                })
                .clone();
            for n in &mut near {
                n.count *= count;
            }
            for (place, _) in &places {
                let at = out.by_place.entry(*place).or_default();
                if !at.contains(&lootable) {
                    at.push(lootable);
                }
            }
            out.by_lootable
                .entry(lootable)
                .or_default()
                .push(LootPlacement {
                    socpak,
                    placed,
                    count,
                    places,
                    near,
                });
        }
        // A stable order whatever order the socpaks were read in.
        for list in out.by_lootable.values_mut() {
            list.sort_by(|a, b| a.socpak.cmp(&b.socpak).then(a.count.cmp(&b.count)));
        }
        for list in out.by_place.values_mut() {
            list.sort_by_key(Guid::to_string);
        }
        out
    }

    /// The lootables placed at a `StarMapObject`.
    pub fn at(&self, place: &Guid) -> &[Guid] {
        self.by_place.get(place).map_or(&[], Vec::as_slice)
    }
}

impl RecordCollection for LootPlacements {
    type Item = Vec<LootPlacement>;

    fn get(&self, guid: &Guid) -> Option<&Vec<LootPlacement>> {
        self.by_lootable.get(guid)
    }

    fn len(&self) -> usize {
        self.by_lootable.len()
    }

    fn iter(&self) -> impl Iterator<Item = (&Guid, &Vec<LootPlacement>)> + '_ {
        self.by_lootable.iter()
    }
}

/// The nearest named place of every realization of `socpak` that stands on a
/// body, within [`NEAR_RANGE`].
fn near_sites(
    containers: &ObjectContainers,
    socpak: &str,
    by_body: &HashMap<Guid, Vec<(Guid, [f64; 3])>>,
) -> Vec<Near> {
    let near = containers.sites_of(socpak).into_iter().filter_map(|site| {
        let at = containers.get(site.outermost?).position()?;
        let (place, distance) = by_body
            .get(&site.place)?
            .iter()
            .map(|(place, p)| {
                let d = (0..3)
                    .map(|i| (p[i] - at[i]).powi(2))
                    .fold(0.0, |a, b| a + b);
                (*place, d.sqrt())
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        (distance <= NEAR_RANGE).then_some(Near {
            place,
            body: site.place,
            distance,
            count: 1,
        })
    });
    merge_near(near.collect())
}

/// Give every spawn point to the nearest area up its containment chain, as
/// the preset entry its tags pick. An area without any point counts as a
/// [`Placed::Container`].
fn count_points(
    containers: &ObjectContainers,
    hits: &HashMap<String, Vec<Found>>,
    lootables: &Lootables,
    counts: &mut HashMap<(Guid, String, Placed), usize>,
) {
    #[derive(Default)]
    struct Points<'a> {
        cooked: HashMap<&'a [Guid], usize>,
        tagged: HashMap<&'a [Guid], usize>,
    }
    // Area (its socpak and entity) → class, preset and the points in it.
    let mut areas: HashMap<(&str, &str), (Option<Guid>, Guid, Points)> = HashMap::new();
    for (socpak, list) in hits {
        for found in list {
            if let Found::Area { id, entity, preset } = found {
                areas.insert((socpak, id), (*entity, *preset, Points::default()));
            }
        }
    }
    let mut outside = 0;
    for (socpak, list) in hits {
        let mut points = Points::default();
        for found in list {
            if let Found::Point { tags, cooked } = found {
                let group = if *cooked {
                    &mut points.cooked
                } else {
                    &mut points.tagged
                };
                *group.entry(tags).or_default() += 1;
            }
        }
        if points.cooked.is_empty() && points.tagged.is_empty() {
            continue;
        }
        // Up from the point's socpak, as `ObjectContainers::sites_of` walks
        // (no area is above a named place).
        let mut reached = false;
        let mut stack: Vec<(PlacementId, usize)> = containers
            .nesting(socpak)
            .iter()
            .map(|&id| (id, 0))
            .collect();
        while let Some((id, depth)) = stack.pop() {
            let placement = containers.get(id);
            let key = (placement.socpak(), placement.entity_guid());
            if let Some((_, _, inside)) = areas.get_mut(&key) {
                reached = true;
                for (tags, n) in &points.cooked {
                    *inside.cooked.entry(tags).or_default() += n;
                }
                for (tags, n) in &points.tagged {
                    *inside.tagged.entry(tags).or_default() += n;
                }
            } else if depth < 64 && placement.starmap_guid().is_none() {
                match containers.parent_entity(id) {
                    Some(parent) => stack.push((parent, depth + 1)),
                    None => stack.extend(
                        containers
                            .nesting(placement.socpak())
                            .iter()
                            .map(|&up| (up, depth + 1)),
                    ),
                }
            }
        }
        if !reached {
            outside += points
                .cooked
                .values()
                .chain(points.tagged.values())
                .sum::<usize>();
        }
    }
    let mut empty = 0;
    for ((socpak, _), (entity, preset, inside)) in &areas {
        let Some(lootable) = lootables.get(preset) else {
            continue;
        };
        // The client queries tag points only without cooked ones.
        let points = if inside.cooked.is_empty() {
            &inside.tagged
        } else {
            &inside.cooked
        };
        let mut add = |placed, n| {
            *counts
                .entry((*preset, socpak.to_string(), placed))
                .or_default() += n;
        };
        if points.is_empty() {
            empty += 1;
            add(Placed::Container { entity: *entity }, 1);
        }
        for (tags, n) in points {
            let entry = lootable.entry_for(tags);
            add(
                Placed::Points {
                    entity: *entity,
                    entry,
                },
                *n,
            );
        }
    }
    info!(
        areas = areas.len(),
        empty,
        points_outside = outside,
        "loot areas joined"
    );
}

/// What a socpak member's entities contribute.
fn placements_in(member: &str, root: &XmlNode, lootables: &Lootables) -> Vec<Found> {
    let cooked = member
        .to_ascii_lowercase()
        .ends_with(ObjectContainers::SLOT_SPAWN_POINTS);
    let mut out = Vec::new();
    let spawn_point: Guid = SPAWN_POINT.parse().expect("a valid GUID literal");
    for entity in root.find_all("Entity") {
        if cooked {
            let tags = entity.attr("tags").unwrap_or_default().split(',');
            let mut tags: Vec<Guid> = tags.filter_map(|t| t.trim().parse().ok()).collect();
            tags.sort_by_key(Guid::to_string);
            out.push(Found::Point { tags, cooked });
            continue;
        }
        let class = entity
            .attr("EntityClassGUID")
            .and_then(|v| v.parse::<Guid>().ok());
        if let Some(c) = class
            && lootables.contains(&c)
        {
            out.push(Found::Lootable(c, Placed::Entity));
        }
        // The entity's own components, not those of entities nested in it
        // (find_all visits those as entities of their own).
        let mut configs: Vec<Guid> = Vec::new();
        let mut tags: Vec<Guid> = Vec::new();
        let mut nests = false;
        let mut stack: Vec<&XmlNode> = entity.children.iter().collect();
        while let Some(node) = stack.pop() {
            match node.tag.as_str() {
                "Entity" => continue,
                "looseSubConfigBase" => configs.extend(
                    ["multiConfigRef", "subConfigRef"]
                        .iter()
                        .filter_map(|key| node.attr(key)?.parse::<Guid>().ok()),
                ),
                // An authored `SubConfigGUID` in place of a loose config
                // (Nyx I's locations).
                "HarvestableComponent" => configs.extend(
                    node.attr("SubConfigGUID")
                        .and_then(|v| v.parse::<Guid>().ok()),
                ),
                "EntityComponentObjectContainer" => {
                    nests |= node.attr("objectContainer").is_some_and(|v| !v.is_empty());
                }
                "Tag" => tags.extend(node.attr("TagId").and_then(|v| v.parse::<Guid>().ok())),
                _ => {}
            }
            stack.extend(node.children.iter());
        }
        let id = entity.attr("EntityCryGUID").map(str::to_ascii_lowercase);
        for config in configs {
            let Some(lootable) = lootables.get(&config) else {
                continue;
            };
            match &id {
                Some(id) if nests && !lootable.entries.is_empty() => out.push(Found::Area {
                    id: id.clone(),
                    entity: class,
                    preset: config,
                }),
                _ => out.push(Found::Lootable(config, Placed::Container { entity: class })),
            }
        }
        if tags.contains(&spawn_point) {
            tags.sort_by_key(Guid::to_string);
            out.push(Found::Point {
                tags,
                cooked: false,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Lootable, LootableKind, PresetEntry};

    fn graph(placements: serde_json::Value) -> ObjectContainers {
        serde_json::from_value(serde_json::json!({ "placements": placements })).unwrap()
    }

    fn placement(key: u8, socpak: &str, nests: &str, starmap: Option<&str>) -> serde_json::Value {
        let mut k = [0u8; 16];
        k[0] = key;
        serde_json::json!({
            "key": k,
            "disp": format!("{key:08x}-0000-0000-0000-000000000000"),
            "socpak": socpak,
            "parent": null,
            "nests": nests,
            "starmap": starmap,
            "starmap_guid": starmap,
            "name": "",
            "pos": null,
            "orbit": null,
            "is_leaf": starmap.is_some(),
        })
    }

    const MOON: &str = "11111111-1111-1111-1111-111111111111";
    const RACK: &str = "22222222-2222-2222-2222-222222222222";
    const CORPSE: &str = "33333333-3333-3333-3333-333333333333";

    /// A bunker 300 m from a named outpost is near it, its twin 50 km away
    /// is near nothing; both count on the moon.
    #[test]
    fn compose_finds_the_nearest_named_place() {
        const OUTPOST: &str = "44444444-4444-4444-4444-444444444444";
        let at = |mut p: serde_json::Value, pos: [f64; 3]| {
            p["pos"] = serde_json::json!(pos);
            p
        };
        let g = graph(serde_json::json!([
            at(
                placement(1, "teststantonsystem.socpak", "moon.socpak", Some(MOON)),
                [9.0e9, 0.0, 0.0]
            ),
            at(
                placement(2, "moon.socpak", "outpost.socpak", Some(OUTPOST)),
                [1_000.0, 0.0, 0.0]
            ),
            at(
                placement(3, "moon.socpak", "bunker.socpak", None),
                [1_300.0, 0.0, 0.0]
            ),
            at(
                placement(4, "moon.socpak", "bunker.socpak", None),
                [51_000.0, 0.0, 0.0]
            ),
        ]));
        let guid = |s: &str| s.parse::<Guid>().unwrap();
        let rack = Found::Lootable(guid(RACK), Placed::Container { entity: None });
        let hits = HashMap::from([("bunker.socpak".to_string(), vec![rack.clone(), rack])]);
        let p = LootPlacements::compose(&g, &hits, &Lootables::new());
        let racks = &p.get(&guid(RACK)).unwrap()[0];
        assert_eq!(racks.at(&guid(MOON)), 4);
        assert_eq!(
            racks.near,
            [Near {
                place: guid(OUTPOST),
                body: guid(MOON),
                distance: 300.0,
                count: 2
            }]
        );
    }

    /// A room used by two areas: each point counts under the preset of the
    /// area above it, as the entry its tags pick; an area without points
    /// stays a container.
    #[test]
    fn compose_gives_points_to_the_area_above() {
        const PRESET: &str = "55555555-5555-5555-5555-555555555555";
        const TAG: &str = "66666666-6666-6666-6666-666666666666";
        let g = graph(serde_json::json!([
            placement(1, "sys.socpak", "moon.socpak", Some(MOON)),
            placement(2, "moon.socpak", "room.socpak", None),
            placement(3, "moon.socpak", "empty.socpak", None),
            placement(4, "room.socpak", "corner.socpak", None),
        ]));
        let guid = |s: &str| s.parse::<Guid>().unwrap();
        let point = |tag: &str, cooked| Found::Point {
            tags: vec![guid(tag)],
            cooked,
        };
        let area = |key: u8| Found::Area {
            id: format!("{key:08x}-0000-0000-0000-000000000000"),
            entity: None,
            preset: guid(PRESET),
        };
        let hits = HashMap::from([
            ("moon.socpak".to_string(), vec![area(2), area(3)]),
            (
                "corner.socpak".to_string(),
                vec![
                    point(TAG, true),
                    point(TAG, true),
                    point(RACK, true),
                    // Not queried: the area has cooked points.
                    point(TAG, false),
                ],
            ),
        ]);
        let mut lootables = Lootables::new();
        lootables.by_guid.insert(
            guid(PRESET),
            Lootable {
                kind: LootableKind::Harvestable,
                configs: Vec::new(),
                entries: vec![PresetEntry {
                    name: String::new(),
                    tags: vec![guid(TAG)],
                }],
            },
        );
        let p = LootPlacements::compose(&g, &hits, &lootables);
        let mut placed: Vec<(usize, Placed)> = p
            .get(&guid(PRESET))
            .unwrap()
            .iter()
            .map(|p| (p.at(&guid(MOON)), p.placed))
            .collect();
        placed.sort_by_key(|p| format!("{p:?}"));
        let points = |entry| Placed::Points {
            entity: None,
            entry,
        };
        assert_eq!(
            placed,
            [
                (1, Placed::Container { entity: None }),
                (1, points(None)),
                (2, points(Some(0))),
            ]
        );
    }

    /// Two racks in an outpost placed twice on a moon: 4 there; a corpse in
    /// a socpak nothing includes belongs nowhere.
    #[test]
    fn compose_counts_entities_times_realizations() {
        let g = graph(serde_json::json!([
            placement(1, "sys.socpak", "moon.socpak", Some(MOON)),
            placement(2, "moon.socpak", "outpost.socpak", None),
            placement(3, "moon.socpak", "outpost.socpak", None),
        ]));
        let guid = |s: &str| s.parse::<Guid>().unwrap();
        let rack = Found::Lootable(guid(RACK), Placed::Container { entity: None });
        let hits = HashMap::from([
            ("outpost.socpak".to_string(), vec![rack.clone(), rack]),
            (
                "cave.socpak".to_string(),
                vec![Found::Lootable(guid(CORPSE), Placed::Entity)],
            ),
        ]);
        let p = LootPlacements::compose(&g, &hits, &Lootables::new());
        let racks = p.get(&guid(RACK)).unwrap();
        assert_eq!(racks.len(), 1);
        assert_eq!(racks[0].count, 2);
        assert_eq!(racks[0].at(&guid(MOON)), 4);
        assert_eq!(p.at(&guid(MOON)), [guid(RACK)]);
        assert!(p.get(&guid(CORPSE)).unwrap()[0].places.is_empty());
    }
}
