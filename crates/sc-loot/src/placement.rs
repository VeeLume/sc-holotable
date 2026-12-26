//! Where lootables sit in the world: the object containers (socpaks) that
//! place them, and the star-map places those belong to.
//!
//! A socpak's `entdata` entity places a lootable in one of two ways (LIVE
//! 4.10, `just verify loot`):
//! - its `EntityClassGUID` is a lootable entity (corpses, lootable
//!   carryables, a few placed NPCs);
//! - it is an area: it carries a harvestable slot config
//!   ([`slot_config`]), and what that spawns comes at the points in it.
//!
//! An area nests an object container, or it is a node of the map's
//! hierarchy with the containers below it (Nyx I's locations,
//! [`HierarchyNode`](sc_locations::HierarchyNode)). The client takes the
//! spawn points cooked into the containers in there, or without any the tag
//! points ([`SpawnPoint`]), and draws what each spawns from the slot config
//! ([`Lootable::spawns`](crate::Lootable::spawns)), so the same room holds
//! other loot under another preset. A point belongs to the nearest area
//! above it (client `CHarvestableComponent::InitializeSlotMetadata`); an
//! area without points spawns nothing.
//!
//! Where in a place the loot stands is
//! [`Lootables::spots`](crate::Lootables::spots).
//!
//! The same hierarchy gives a place loot themes
//! ([`LootContext`](crate::LootContext)): a tile used by two factions is two
//! placements, one per [`LootPlacement::themes`].
//!
//! Where a socpak belongs comes from [`ObjectContainers::places_of`]: the
//! nearest named place up its containment chain; a piece of an outpost or
//! distribution centre goes to the one it was placed for. What stands by
//! itself (caves, wrecks) only reaches the planet or moon. Nyx I's outposts
//! are no places of their own on the star map, so its loot counts for the
//! planet and [`LootPlacement::markers`] says which outpost it is in. A
//! socpak no placement includes belongs nowhere: event and mission content
//! (Siege of Orison, the Fleet Week platforms, hijacked ships, derelicts
//! spawned for missions, most bunker layouts). NPC actors
//! mostly spawn rather than being placed. The DCB itself names almost none
//! of this (`where_dig`).
//!
//! [`LootPlacements::cook`] needs a **live** p4k; the join
//! ([`LootPlacements::compose`]) is unit-tested.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use sc_extract::object_container::XmlNode;
use sc_extract::{AssetSource, Guid, RecordCollection, Result};
use sc_locations::{
    MapMarker, ObjectContainers, Placement, PlacementId, SpawnPoint, normalize_socpak_path,
    slot_config,
};
use serde::{Deserialize, Serialize};
use tracing::info;

use crate::Lootables;

/// The farthest a [`Near`] place is reported, m. On LIVE 5.0 the loot of an
/// outpost's own structures sits within about 600 m of it, and what stands
/// by itself up to here is still "near" it; most of the rest is over 50 km
/// from any named place.
pub const NEAR_RANGE: f64 = 10_000.0;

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
    /// Spawn points inside an area (an entity of class `entity` that carries
    /// the lootable, a slot config) where one of its containers can stand.
    /// `entry` is the preset entry they take, an index into
    /// [`Lootable::entries`](crate::Lootable::entries); `None` for a
    /// preset's default config and for a lootable that is no preset.
    Points {
        entity: Option<Guid>,
        entry: Option<usize>,
    },
}

/// What one entity of a socpak contributes to [`LootPlacements::compose`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// It is an entity of this lootable class.
    Lootable(Guid),
    /// It carries a slot config for the spawn points below it.
    Area {
        /// Its `EntityCryGUID` ([`Placement::entity_guid`]).
        id: String,
        /// Its class.
        entity: Option<Guid>,
        /// The slot config ([`slot_config`]), one with loot or not.
        slots: Guid,
    },
    /// It is a [`SpawnPoint`].
    Point { tags: Vec<Guid>, cooked: bool },
}

/// What the entities around a socpak decide about the loot in it
/// ([`LootPlacements::around`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Surroundings {
    /// The slot config of the nearest area it is in, which says what spawns
    /// at its points
    /// ([`InteriorRoot::slots`](sc_locations::InteriorRoot::slots)).
    pub slots: Option<Guid>,
    /// The themes the place adds, as [`LootPlacement::themes`].
    pub themes: Vec<Guid>,
    /// The `StarMapObject`s where it is so, each with how many times the
    /// socpak is realized there.
    pub places: Vec<(Guid, usize)>,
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
    /// The chance that a container stands at one of them
    /// ([`Spawns::chance`](crate::Spawns::chance)), on average; 1 for
    /// [`Placed::Entity`]. `count * chance` of them are there at a time.
    pub chance: f64,
    /// The `LootThemeRecord`s the place adds to the lootable's own
    /// ([`Lootables::place_themes`]); empty but on Nyx I. A lootable whose
    /// socpak is used under different themes has one placement for each.
    #[serde(default)]
    pub themes: Vec<Guid>,
    /// The `StarMapObject`s the socpak belongs to, each with how many times
    /// the socpak is realized there ([`ObjectContainers::places_of`]);
    /// empty when nothing includes it.
    pub places: Vec<(Guid, usize)>,
    /// The named places near its realizations on a planet or moon, nearest
    /// first; a realization with none within [`NEAR_RANGE`] has no entry.
    #[serde(default)]
    pub near: Vec<Near>,
    /// The map locations it sits in ([`LootPlacements::marker`]), each with
    /// how many of the loot entities counted in `places` are there, sorted by
    /// ID; empty but on Nyx I.
    #[serde(default)]
    pub markers: Vec<(String, usize)>,
}

impl LootPlacement {
    /// How many entities or points place the lootable at `place`: [`count`](Self::count)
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
    /// The map locations that hold loot, by `EntityCryGUID`.
    #[serde(default)]
    markers: HashMap<String, MapMarker>,
    /// Socpak → what is around it, where that is anything.
    #[serde(default)]
    around: HashMap<String, Vec<Surroundings>>,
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
            found_in(member, root, lootables)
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
        let mut counts: Counts = HashMap::new();
        for (socpak, list) in hits {
            for found in list {
                if let Found::Lootable(lootable) = found {
                    let key = (*lootable, socpak.clone(), Placed::Entity, Above::default());
                    counts.entry(key).or_default().add(1, 1.0);
                }
            }
        }
        let areas = Areas::new(hits);
        count_points(containers, hits, &areas, lootables, &mut counts);
        let by_body = containers.places_by_body();
        let mut sites: HashMap<String, Vec<Sites>> = HashMap::new();
        // A placement without its count, what is near and its markers.
        type Key = (Guid, String, Placed, Vec<Guid>, Vec<(Guid, usize)>);
        type Merged = (Count, Vec<Near>, HashMap<String, usize>);
        let mut merged: HashMap<Key, Merged> = HashMap::new();
        for ((lootable, socpak, placed, within), counted) in counts {
            let count = counted.count;
            let own;
            let sites = if let Some(place) = within.place {
                own = [Sites {
                    places: HashMap::from([(place, 1)]),
                    ..Sites::default()
                }];
                &own[..]
            } else {
                sites
                    .entry(socpak.clone())
                    .or_insert_with(|| sites_by_context(containers, &socpak, &by_body))
            };
            // Realizations under the same themes are one placement.
            type At = (HashMap<Guid, usize>, Vec<Near>, HashMap<String, usize>);
            let mut by_themes: HashMap<Vec<Guid>, At> = HashMap::new();
            for s in sites {
                let above: Vec<Guid> = s.contexts.iter().chain(&within.contexts).copied().collect();
                let (places, near, markers) =
                    by_themes.entry(lootables.place_themes(&above)).or_default();
                for (place, n) in &s.places {
                    *places.entry(*place).or_default() += n;
                }
                near.extend(s.near.iter().map(|n| Near {
                    count: n.count * count,
                    ..*n
                }));
                // The innermost location counts.
                let times = s.places.values().sum::<usize>();
                if let Some(id) = &within.marker {
                    *markers.entry(id.clone()).or_default() += times * count;
                } else {
                    for (id, n) in &s.markers {
                        *markers.entry(id.clone()).or_default() += n * count;
                    }
                }
            }
            for (themes, (places, near, markers)) in by_themes {
                let mut places: Vec<(Guid, usize)> = places.into_iter().collect();
                places.sort_by_key(|(g, _)| g.to_string());
                let m = merged
                    .entry((lootable, socpak.clone(), placed, themes, places))
                    .or_default();
                m.0.add(count, counted.filled);
                m.1.extend(near);
                for (id, n) in markers {
                    *m.2.entry(id).or_default() += n;
                }
            }
        }
        let marked: HashMap<&str, &MapMarker> = (containers.markers())
            .filter_map(|(_, n)| Some((n.entity_guid.as_str(), n.marker.as_ref()?)))
            .collect();
        let mut out = Self {
            around: surroundings(containers, &areas, lootables),
            ..Self::default()
        };
        for ((lootable, socpak, placed, themes, places), (counted, near, markers)) in merged {
            for (place, _) in &places {
                let at = out.by_place.entry(*place).or_default();
                if !at.contains(&lootable) {
                    at.push(lootable);
                }
            }
            let mut markers: Vec<(String, usize)> =
                markers.into_iter().filter(|(_, n)| *n > 0).collect();
            markers.sort();
            for (id, _) in &markers {
                if !out.markers.contains_key(id)
                    && let Some(marker) = marked.get(id.as_str())
                {
                    out.markers.insert(id.clone(), (*marker).clone());
                }
            }
            out.by_lootable
                .entry(lootable)
                .or_default()
                .push(LootPlacement {
                    socpak,
                    placed,
                    count: counted.count,
                    chance: counted.filled / counted.count as f64,
                    themes,
                    places,
                    near: merge_near(near),
                    markers,
                });
        }
        // A stable order whatever order the socpaks were read in.
        for list in out.by_lootable.values_mut() {
            list.sort_by_cached_key(|p| {
                let themes: Vec<String> = p.themes.iter().map(Guid::to_string).collect();
                (p.socpak.clone(), p.count, themes, format!("{:?}", p.placed))
            });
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

    /// What decides from outside about the loot in a socpak (any spelling of
    /// its path), most often realized first; empty when nothing does, and
    /// for a socpak that no place includes (missions, events). More
    /// than one when it is used in several ways: pick by
    /// [`places`](Surroundings::places).
    ///
    /// Needed for a socpak that is read by its path. A place's own
    /// [`interior_roots`](ObjectContainers::interior_roots) already have
    /// their slot configs.
    ///
    /// ```no_run
    /// # use sc_extract::AssetSource;
    /// # use sc_locations::{InteriorRoot, LocationInterior};
    /// # use sc_loot::{LootPlacements, Lootables};
    /// # fn f(assets: &AssetSource, placements: &LootPlacements, lootables: &Lootables,
    /// #      path: &str) -> Result<(), Box<dyn std::error::Error>> {
    /// let around = placements.around(path).first();
    /// let root = InteriorRoot {
    ///     slots: around.and_then(|a| a.slots),
    ///     ..InteriorRoot::new(path)
    /// };
    /// let interior = LocationInterior::read(assets, &[root], 5_000.0)?;
    /// println!("{} loot spots", lootables.spots(&interior).len());
    /// # Ok(())
    /// # }
    /// ```
    pub fn around(&self, socpak: &str) -> &[Surroundings] {
        self.around
            .get(&normalize_socpak_path(socpak))
            .map_or(&[], Vec::as_slice)
    }

    /// The map location with this ID ([`LootPlacement::markers`],
    /// [`DropSource::markers`](crate::DropSource::markers)): its name and
    /// where it is on the planet.
    pub fn marker(&self, id: &str) -> Option<&MapMarker> {
        self.markers.get(id)
    }

    /// Every map location that holds loot, by ID.
    pub fn markers(&self) -> impl Iterator<Item = (&str, &MapMarker)> + '_ {
        self.markers.iter().map(|(id, m)| (id.as_str(), m))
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

/// How many entities or points place a lootable: by lootable, socpak, how,
/// and what is above it within that socpak.
type Counts = HashMap<(Guid, String, Placed, Above), Count>;

#[derive(Debug, Clone, Copy, Default)]
struct Count {
    count: usize,
    /// How many of them hold something on average.
    filled: f64,
}

impl Count {
    fn add(&mut self, count: usize, filled: f64) {
        self.count += count;
        self.filled += filled;
    }
}

/// What an entity sits in, up its socpak's hierarchy.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
struct Above {
    /// The context presets, outermost first.
    contexts: Vec<Guid>,
    /// The innermost location with a map marker.
    marker: Option<String>,
    /// The `StarMapObject` that the area itself is, or a piece of; `None`
    /// for one inside a place, whose socpak tells.
    place: Option<Guid>,
}

impl Above {
    /// Of an entity and of what it nests under in its socpak.
    fn of(containers: &ObjectContainers, socpak: &str, entity_guid: &str) -> Self {
        let mut above = Self::default();
        for node in containers.enclosing(socpak, entity_guid) {
            above.contexts.extend(node.context);
            if above.marker.is_none() && node.marker.is_some() {
                above.marker = Some(node.entity_guid.clone());
            }
        }
        above.contexts.reverse();
        above
    }
}

/// The realizations of a socpak under the same contexts.
#[derive(Default)]
struct Sites {
    contexts: Vec<Guid>,
    places: HashMap<Guid, usize>,
    /// The nearest named place of each that stands on a body, within
    /// [`NEAR_RANGE`].
    near: Vec<Near>,
    /// How many of them each map location holds.
    markers: HashMap<String, usize>,
}

/// Where `socpak` is realized, by the contexts above it; one without places
/// when nothing includes it.
fn sites_by_context(
    containers: &ObjectContainers,
    socpak: &str,
    by_body: &HashMap<Guid, Vec<(Guid, [f64; 3])>>,
) -> Vec<Sites> {
    let mut out: Vec<Sites> = Vec::new();
    for site in containers.sites_of(socpak) {
        let below = site.outermost.map(|id| containers.get(id));
        let Above {
            contexts, marker, ..
        } = below.map_or_else(Above::default, |p| {
            Above::of(containers, p.socpak(), p.entity_guid())
        });
        let i = out
            .iter()
            .position(|s| s.contexts == contexts)
            .unwrap_or_else(|| {
                out.push(Sites {
                    contexts,
                    ..Sites::default()
                });
                out.len() - 1
            });
        *out[i].places.entry(site.place).or_default() += 1;
        if let Some(id) = marker {
            *out[i].markers.entry(id).or_default() += 1;
        }
        out[i]
            .near
            .extend(below.and_then(|p| nearest(p.position()?, site.place, by_body)));
    }
    if out.is_empty() {
        out.push(Sites::default());
    }
    out
}

/// The named place nearest to `at` on `body`, within [`NEAR_RANGE`].
fn nearest(
    at: [f64; 3],
    body: Guid,
    by_body: &HashMap<Guid, Vec<(Guid, [f64; 3])>>,
) -> Option<Near> {
    let (place, distance) = by_body
        .get(&body)?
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
        body,
        distance,
        count: 1,
    })
}

/// Every entity that carries a slot config: socpak → `EntityCryGUID` → its
/// class and the config.
struct Areas<'a>(HashMap<&'a str, HashMap<&'a str, (Option<Guid>, Guid)>>);

impl<'a> Areas<'a> {
    fn new(hits: &'a HashMap<String, Vec<Found>>) -> Self {
        let mut areas: HashMap<_, HashMap<_, _>> = HashMap::new();
        for (socpak, list) in hits {
            for found in list {
                if let Found::Area { id, entity, slots } = found {
                    let of = areas.entry(socpak.as_str()).or_default();
                    of.insert(id.as_str(), (*entity, *slots));
                }
            }
        }
        Self(areas)
    }

    /// The nearest area around a placement within its socpak, itself first:
    /// its socpak, ID and slot config.
    fn around(
        &self,
        containers: &ObjectContainers,
        placement: &Placement,
    ) -> Option<(&'a str, &'a str, Guid)> {
        let (socpak, areas) = self.0.get_key_value(placement.socpak())?;
        let entity = placement.entity_guid();
        let above = containers.enclosing(socpak, entity).skip(1);
        std::iter::once(entity)
            .chain(above.map(|n| n.entity_guid.as_str()))
            .find_map(|id| areas.get_key_value(id))
            .map(|(id, (_, slots))| (*socpak, *id, *slots))
    }
}

/// What is around every nested socpak, where that is anything.
fn surroundings(
    containers: &ObjectContainers,
    areas: &Areas,
    lootables: &Lootables,
) -> HashMap<String, Vec<Surroundings>> {
    let nested: HashSet<&str> = (containers.iter())
        .filter_map(|(_, p)| p.nested_socpak())
        .collect();
    let mut out = HashMap::new();
    for socpak in nested {
        type Around = (Option<Guid>, Vec<Guid>);
        let mut found: HashMap<Around, HashMap<Guid, usize>> = HashMap::new();
        for site in containers.sites_of(socpak) {
            let path = &site.path;
            let slots = (path.iter())
                .find_map(|&id| areas.around(containers, containers.get(id)))
                .map(|(_, _, slots)| slots);
            let contexts = site.outermost.map_or_else(Vec::new, |id| {
                let p = containers.get(id);
                Above::of(containers, p.socpak(), p.entity_guid()).contexts
            });
            let key = (slots, lootables.place_themes(&contexts));
            *found.entry(key).or_default().entry(site.place).or_default() += 1;
        }
        if found
            .keys()
            .all(|(slots, themes)| slots.is_none() && themes.is_empty())
        {
            continue;
        }
        let mut list: Vec<Surroundings> = (found.into_iter())
            .map(|((slots, themes), places)| {
                let mut places: Vec<(Guid, usize)> = places.into_iter().collect();
                places.sort_by_key(|(g, _)| g.to_string());
                Surroundings {
                    slots,
                    themes,
                    places,
                }
            })
            .collect();
        list.sort_by_cached_key(|s| {
            let times: usize = s.places.iter().map(|(_, n)| n).sum();
            let ids = s.slots.iter().chain(&s.themes).map(Guid::to_string);
            (Reverse(times), ids.collect::<Vec<_>>())
        });
        out.insert(socpak.to_string(), list);
    }
    out
}

/// Give every spawn point to the nearest area above it, up the hierarchy of
/// each socpak and then to what includes that, and count those where the
/// area's slot config can place loot.
fn count_points(
    containers: &ObjectContainers,
    hits: &HashMap<String, Vec<Found>>,
    areas: &Areas,
    lootables: &Lootables,
    counts: &mut Counts,
) {
    #[derive(Default)]
    struct Points<'a> {
        cooked: HashMap<&'a [Guid], usize>,
        tagged: HashMap<&'a [Guid], usize>,
    }
    // Area (its socpak and ID) → the points in it, by the place it is.
    let mut inside: HashMap<(&str, &str), HashMap<Option<Guid>, Points>> = HashMap::new();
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
            if let Some((within, area, _)) = areas.around(containers, placement) {
                reached = true;
                let owner = containers.owner_of(id).map(|o| containers.get(o));
                let place =
                    (placement.starmap_guid()).or_else(|| owner.and_then(Placement::starmap_guid));
                let of = inside.entry((within, area)).or_default();
                let inside = of.entry(place).or_default();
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
    let (mut all, mut empty, mut mixed, mut other) = (0, 0, 0, 0);
    for (socpak, of) in &areas.0 {
        for (id, (entity, slots)) in of {
            let Some(lootable) = lootables.get(slots) else {
                continue;
            };
            all += 1;
            let Some(points) = inside.get(&(*socpak, *id)) else {
                empty += 1;
                continue;
            };
            // The client queries tag points only without cooked ones.
            let cooked = points.values().any(|p| !p.cooked.is_empty());
            let tagged = points.values().any(|p| !p.tagged.is_empty());
            mixed += usize::from(cooked && tagged);
            for (place, points) in points {
                let above = Above {
                    place: *place,
                    ..Above::of(containers, socpak, id)
                };
                let points = if cooked {
                    &points.cooked
                } else {
                    &points.tagged
                };
                for (tags, n) in points {
                    let spawns = lootable.spawns(tags);
                    if spawns.containers.is_empty() {
                        other += n;
                        continue;
                    }
                    let placed = Placed::Points {
                        entity: *entity,
                        entry: spawns.entry,
                    };
                    counts
                        .entry((*slots, socpak.to_string(), placed, above.clone()))
                        .or_default()
                        .add(*n, *n as f64 * spawns.chance());
                }
            }
        }
    }
    info!(
        areas = all,
        empty,
        mixed,
        points_without_loot = other,
        points_outside = outside,
        "loot areas joined"
    );
}

/// What a socpak member's entities contribute.
fn found_in(member: &str, root: &XmlNode, lootables: &Lootables) -> Vec<Found> {
    let mut out = Vec::new();
    for entity in root.find_all("Entity") {
        if let Some(SpawnPoint { tags, cooked, .. }) = SpawnPoint::of(member, entity) {
            out.push(Found::Point { tags, cooked });
        }
        let class = entity
            .attr("EntityClassGUID")
            .and_then(|v| v.parse::<Guid>().ok());
        out.extend(class.filter(|c| lootables.contains(c)).map(Found::Lootable));
        if let Some(id) = entity.attr("EntityCryGUID")
            && let Some(slots) = slot_config(entity)
        {
            out.push(Found::Area {
                id: id.to_ascii_lowercase(),
                entity: class,
                slots,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LootConfig, LootContext, Lootable, LootableKind, PresetEntry, SlotWeights};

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

    /// A box in the slots of a preset's entry, filled with this chance.
    fn slot(entry: Option<usize>, initial: f32) -> LootConfig {
        LootConfig {
            entry,
            slot: Some(SlotWeights {
                weight: 1.0,
                initial,
                fits: None,
            }),
            ..crate::tests::config()
        }
    }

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
        let rack = Found::Lootable(guid(RACK));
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
    /// spawns nothing.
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
            slots: guid(PRESET),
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
                // The default config's box, then the entry's.
                configs: vec![slot(None, 0.25), slot(Some(0), 0.5)],
                entries: vec![PresetEntry {
                    name: String::new(),
                    tags: vec![guid(TAG)],
                }],
                other_slots: Vec::new(),
            },
        );
        let p = LootPlacements::compose(&g, &hits, &lootables);
        let mut placed: Vec<(usize, f64, Placed)> = p
            .get(&guid(PRESET))
            .unwrap()
            .iter()
            .map(|p| (p.at(&guid(MOON)), p.chance, p.placed))
            .collect();
        placed.sort_by_key(|p| format!("{p:?}"));
        let points = |entry| Placed::Points {
            entity: None,
            entry,
        };
        assert_eq!(placed, [(1, 0.25, points(None)), (2, 0.5, points(Some(0)))]);
        // From outside, both rooms are in an area with the preset.
        for room in ["corner.socpak", "Data\\Room.socpak", "empty.socpak"] {
            let [around] = p.around(room) else {
                panic!("{room}: {:?}", p.around(room));
            };
            assert_eq!(around.slots, Some(guid(PRESET)));
            assert_eq!(around.places, [(guid(MOON), 1)]);
        }
        assert!(p.around("moon.socpak").is_empty());
    }

    /// Two locations of one map under different factions: each tile's points
    /// count for the location above it, under that location's themes, and a
    /// rack in the tile splits the same way.
    #[test]
    fn compose_splits_by_the_themes_above() {
        const PRESET: &str = "55555555-5555-5555-5555-555555555555";
        let guid = |s: &str| s.parse::<Guid>().unwrap();
        let id = |key: u8| format!("{key:08x}-0000-0000-0000-000000000000");
        let node = |key: u8, parent: Option<usize>, context: Option<u8>| {
            let marker = context
                .map(|_| serde_json::json!({ "starmap": MOON, "name": [key], "position": null }));
            serde_json::json!({
                "entity_guid": id(key), "parent": parent,
                "context": context.map(id), "marker": marker
            })
        };
        let g: ObjectContainers = serde_json::from_value(serde_json::json!({
            "placements": [
                placement(1, "sys.socpak", "map.socpak", Some(MOON)),
                placement(2, "map.socpak", "tile.socpak", None),
                placement(3, "map.socpak", "tile.socpak", None),
            ],
            "hierarchy": { "map.socpak": [
                node(20, None, Some(120)),
                node(21, None, Some(121)),
                node(2, Some(0), None),
                node(3, Some(1), None),
                node(22, None, Some(120)),
            ] },
        }))
        .unwrap();
        let area = |key: u8| Found::Area {
            id: id(key),
            entity: None,
            slots: guid(PRESET),
        };
        let rack = Found::Lootable(guid(RACK));
        let point = Found::Point {
            tags: Vec::new(),
            cooked: true,
        };
        let hits = HashMap::from([
            // 22 has nothing below it: nothing spawns there.
            ("map.socpak".to_string(), vec![area(20), area(21), area(22)]),
            ("tile.socpak".to_string(), vec![rack, point.clone(), point]),
        ]);
        let mut lootables = Lootables::new();
        lootables.by_guid.insert(
            guid(PRESET),
            Lootable {
                kind: LootableKind::Harvestable,
                configs: vec![slot(None, 1.0)],
                entries: Vec::new(),
                other_slots: Vec::new(),
            },
        );
        for n in [120, 121] {
            let context = LootContext {
                themes: vec![guid(&id(n + 100))],
                ignores: Vec::new(),
            };
            lootables.contexts.insert(guid(&id(n)), context);
        }
        let p = LootPlacements::compose(&g, &hits, &lootables);
        let of = |lootable: &str| -> Vec<(usize, Vec<Guid>)> {
            let list = p.get(&guid(lootable)).unwrap().iter();
            list.map(|p| (p.at(&guid(MOON)), p.themes.clone()))
                .collect()
        };
        let both = |n| vec![(n, vec![guid(&id(220))]), (n, vec![guid(&id(221))])];
        assert_eq!(of(PRESET), both(2));
        let mut around: Vec<Guid> = (p.around("tile.socpak").iter())
            .flat_map(|a| a.themes.clone())
            .collect();
        around.sort_by_key(Guid::to_string);
        assert_eq!(around, [guid(&id(220)), guid(&id(221))]);
        assert_eq!(of(RACK), both(1));
        // Each location holds its own: points directly, the rack by its tile.
        let at = |lootable: &str| -> Vec<(String, usize)> {
            let list = p.get(&guid(lootable)).unwrap().iter();
            list.flat_map(|p| p.markers.clone()).collect()
        };
        assert_eq!(at(PRESET), [(id(20), 2), (id(21), 2)]);
        assert_eq!(at(RACK), [(id(20), 1), (id(21), 1)]);
        assert_eq!(p.marker(&id(21)).unwrap().name, [21]);
        assert_eq!(p.markers().count(), 2);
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
        let rack = Found::Lootable(guid(RACK));
        let hits = HashMap::from([
            ("outpost.socpak".to_string(), vec![rack.clone(), rack]),
            (
                "cave.socpak".to_string(),
                vec![Found::Lootable(guid(CORPSE))],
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
