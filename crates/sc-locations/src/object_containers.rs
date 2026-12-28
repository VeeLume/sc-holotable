//! The object-container **placement graph** — one walk over the socpaks, from
//! which the location-domain socpak products are projected.
//!
//! The object containers (`.socpak`) place every body / station / outpost /
//! mission-location as an `<Entity>` in a containment graph. Three things the
//! rest of the crate needs are all **projections of this one graph**:
//!
//! - mission DataSet `crc32(EntityCryGUID chain)` → station name
//!   ([`crate::Universe::by_mission_crc`]),
//! - `StarMapObject` ↔ realizing socpak ([`Self::realized_socpaks`] /
//!   [`Self::locations_in`] / [`Self::placements_of`]),
//! - `StarMapObject` → 3D position for route planning ([`crate::Place::position`] /
//!   [`crate::Place::global_position`]).
//!
//! Previously each was a separate scan of the same files. Parsing the ~9.5k
//! socpaks is the entire cost (minutes; indexing and the CRC walk are
//! milliseconds), so this module is the single tolerant walk, and its output is
//! serde-capable so consumers persist it instead of re-walking.
//!
//! ## The tolerant-harvest contract (correctness — do not regress)
//!
//! **The placement is primary; identity is layered.** We index every placement
//! entity (`EntityCryGUID` + `Pos`); `starmapRecord`, a mission template, and the
//! entity `Name` are *optional* facets. Real objects exist with none of them
//! beyond a position (unnamed outposts, mission-objective points, easter eggs) —
//! so we **never gate on `starmapRecord`**, accept **any** `EntityClass`, and
//! search `starmapRecord` on **any** descendant node (`SObjectMetadataParams`,
//! `<Elem>`, `<Child>`), never just the first. Live 4.8 renamed the pre-4.8
//! `SNavPointObjectMetadataParams` → `SObjectMetadataParams`; the tag-agnostic
//! search means we don't care.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};

use sc_extract::object_container::{Socpak, XmlNode, decode};
use sc_extract::{AssetSource, Guid, LocaleHashes, Result, crc32_ieee};
use serde::{Deserialize, Serialize};
use tracing::{debug, warn};

use crate::interior::{self, InteriorRoot};
use crate::spawn_points::slot_config;

// ── GUID canonicalization + CRC (shared by the projections) ─────────────────

/// Canonical 16-byte GUID storage key (rendering-independent).
pub(crate) type Key = [u8; 16];
/// CryGUID display byte order: `[b7 b6 b5 b4]-[b3 b2]-[b1 b0]-[b15 b14]-[b13..b8]`.
const MAP: [usize; 16] = [7, 6, 5, 4, 3, 2, 1, 0, 15, 14, 13, 12, 11, 10, 9, 8];

fn hex16(s: &str) -> Option<[u8; 16]> {
    let h: Vec<u8> = s.bytes().filter(u8::is_ascii_hexdigit).collect();
    if h.len() != 32 {
        return None;
    }
    let mut b = [0u8; 16];
    for i in 0..16 {
        b[i] = ((h[i * 2] as char).to_digit(16)? * 16 + (h[i * 2 + 1] as char).to_digit(16)?) as u8;
    }
    Some(b)
}
/// `EntityCryGUID` (CryGUID display order) → storage key.
pub(crate) fn cry_key(s: &str) -> Option<Key> {
    let db = hex16(s)?;
    let mut b = [0u8; 16];
    for i in 0..16 {
        b[MAP[i]] = db[i];
    }
    Some(b)
}
/// `parentGUID` (standard .NET order) → storage key.
pub(crate) fn std_key(s: &str) -> Option<Key> {
    let d = hex16(s)?;
    Some([
        d[3], d[2], d[1], d[0], d[5], d[4], d[7], d[6], d[8], d[9], d[10], d[11], d[12], d[13],
        d[14], d[15],
    ])
}
/// First non-empty value of `attr` on `e` or any descendant.
pub(crate) fn first_attr<'a>(e: &'a XmlNode, attr: &str) -> Option<&'a str> {
    e.descendants()
        .find_map(|n| n.attr(attr))
        .filter(|s| !s.is_empty())
}
/// Normalize a socpak / objectContainer path: `\`→`/`, lowercase, strip `data/`.
///
/// This is the key form [`ObjectContainers`] uses everywhere a socpak path is a
/// map key (`realized_socpaks` / `locations_in` / `Placement::socpak`). Live
/// data mixes `objectcontainers/…`, `ObjectContainers/PU/…`, and
/// `Data\ObjectContainers\…` renderings of the same path — consumers joining on
/// socpak paths must normalize through this same function.
pub fn normalize_socpak_path(raw: &str) -> String {
    let s = raw.replace('\\', "/").to_ascii_lowercase();
    s.strip_prefix("data/").unwrap_or(&s).to_string()
}
/// Parse a `Pos`-style attribute (`"x,y,z"`, comma/space separated).
pub(crate) fn vec3(raw: &str) -> Option<[f64; 3]> {
    let p: Vec<f64> = raw
        .split([',', ' '])
        .filter_map(|s| s.trim().parse().ok())
        .collect();
    (p.len() >= 3).then(|| [p[0], p[1], p[2]])
}

// ── The graph ───────────────────────────────────────────────────────────────

/// Orbital parameters carried by a placement's `EntityComponentOrbit`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Orbit {
    pub radius: f64,
    pub angle: f64,
}

/// Opaque handle to a [`Placement`] within an [`ObjectContainers`] graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlacementId(pub(crate) usize);

/// One placed object-container entity — the primary record. Identity facets
/// (`starmap`, `mission_leaf`, `name`) are optional; a placement is valid with a
/// position alone. Fields are private; read via the accessors below.
#[derive(Serialize, Deserialize)]
pub struct Placement {
    /// `EntityCryGUID` storage key (graph identity).
    pub(crate) key: Key,
    /// `EntityCryGUID` as the lowercase dashed string — the CRC chain uses this.
    pub(crate) disp: String,
    /// Placement socpak (normalized).
    pub(crate) socpak: String,
    /// `parentGUID` storage key (the entity-graph orbital parent), if any.
    pub(crate) parent: Option<Key>,
    /// The place it belongs to (`LocationOwner`, a storage key), if any.
    #[serde(default)]
    pub(crate) owner: Option<Key>,
    /// What spawns at the points in it ([`slot_config`]), if it says so.
    #[serde(default)]
    pub(crate) slots: Option<Guid>,
    /// The socpak this entity realizes (normalized), if any: its
    /// `objectContainer`, else what the main `.xml`'s `<Child>` with its GUID
    /// names (on LIVE 5.0 the only link to the distribution centres).
    pub(crate) nests: Option<String>,
    /// `starmapRecord` (raw string, brace/`.NET` form kept), if any.
    pub(crate) starmap: Option<String>,
    /// `starmapRecord` parsed to a GUID (index/accessor convenience), if valid.
    pub(crate) starmap_guid: Option<Guid>,
    /// Entity `Name` attribute (raw identity fallback).
    pub(crate) name: String,
    /// Entity `Pos` — system-global for system-OC placements, body-local for
    /// sub-body placements.
    pub(crate) pos: Option<[f64; 3]>,
    /// Entity `Rotate` `(w, x, y, z)`, in the frame of `pos`.
    #[serde(default)]
    pub(crate) rot: Option<[f64; 4]>,
    pub(crate) orbit: Option<Orbit>,
    /// A chain **leaf**: has a `starmapRecord` or a mission template.
    pub(crate) is_leaf: bool,
    /// For a `*system.socpak` placement: the rotation `(w, x, y, z)` of the
    /// top-level `<Child>` it nests under in `system.xml`, which the game
    /// turns the authored `Pos` by (Pyro's star: −85.23° about Z). `None`
    /// when that child is not rotated.
    #[serde(default)]
    pub(crate) frame: Option<[f64; 4]>,
}

impl Placement {
    /// The `StarMapObject` this placement realizes, if it names one.
    pub fn starmap_guid(&self) -> Option<Guid> {
        self.starmap_guid
    }
    /// Entity `Pos` — **direct**, as authored (system-global for system-OC
    /// placements, body-local for sub-body ones). No parent substitution.
    pub fn position(&self) -> Option<[f64; 3]> {
        self.pos
    }
    /// Entity `Rotate` as a quaternion `(w, x, y, z)`, in the frame of
    /// [`position`](Self::position); `None` for one that is not turned, and
    /// in a graph persisted before this was read.
    pub fn rotation(&self) -> Option<[f64; 4]> {
        self.rot
    }
    /// The socpak it places ([`normalize_socpak_path`]), if any.
    pub fn nested_socpak(&self) -> Option<&str> {
        self.nests.as_deref()
    }
    /// What spawns at the points in it ([`slot_config`]); `None` for most.
    pub fn slots(&self) -> Option<Guid> {
        self.slots
    }
    pub fn orbit(&self) -> Option<Orbit> {
        self.orbit
    }
    /// The placement socpak (normalized).
    pub fn socpak(&self) -> &str {
        &self.socpak
    }
    /// Raw socpak entity `Name` — the identity for a place with no star-map name.
    pub fn entity_name(&self) -> &str {
        &self.name
    }
    /// The entity's `EntityCryGUID`, lowercase and dashed as authored. Not
    /// unique on its own (cloned containers reuse it); unique with
    /// [`socpak`](Self::socpak). starmap.space keys its containers and POIs
    /// by it.
    pub fn entity_guid(&self) -> &str {
        &self.disp
    }
    /// True when this placement has a `starmapRecord` or a mission template — a
    /// containment-chain leaf (has a mission DataSet CRC).
    pub fn is_mission_leaf(&self) -> bool {
        self.is_leaf
    }
}

/// One realization of a socpak under a named place
/// ([`ObjectContainers::sites_of`]).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Site {
    /// The nearest `StarMapObject` up its containment chain, or the one its
    /// `LocationOwner` belongs to.
    pub place: Guid,
    /// The outermost placement below the place: what stands on it, whose
    /// `Pos` is in the place's own frame. `None` when the place's own
    /// placement includes the socpak.
    pub outermost: Option<PlacementId>,
    /// The placements it is in, from the one that includes the socpak out
    /// to the place's own.
    pub path: Vec<PlacementId>,
}

/// One entity of a socpak's authored hierarchy: the `<Child>` tree of its main
/// `.xml`. Nyx I nests its map this way (sector, cluster, location, tiles)
/// without a `parentGUID` on the entities.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HierarchyNode {
    /// The entity's `EntityCryGUID`, lowercase ([`Placement::entity_guid`]).
    pub entity_guid: String,
    /// The `HierarchicalContextualDataPresetRecord` it carries (the socpak's
    /// member `hcd/<entity GUID>.xml`): the faction, tint, wear and loot
    /// themes of everything below it. LIVE 5.0 has them on Nyx I only.
    pub context: Option<Guid>,
    /// Its map marker, when it is a location of its own.
    #[serde(default)]
    pub marker: Option<MapMarker>,
    /// Its parent's index in the socpak's list.
    parent: Option<usize>,
}

/// The map marker of a location that only its map file knows (the entity's
/// member `metadata/<id>/entitycomponentnavpointmetadata.xml`). LIVE 5.0 has
/// 1,446, all on Nyx I: its outposts share one generic `StarMapObject`, so
/// the entity's GUID is what tells them apart.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MapMarker {
    /// The `StarMapObject` it looks like.
    pub starmap: Guid,
    /// The parts of its name, as hashes of their localization keys
    /// ([`LocaleHashes`]); empty for one without a name.
    pub name: Vec<u32>,
    /// The entity's `Pos`, in the frame of the body the map belongs to, m.
    pub position: Option<[f64; 3]>,
}

impl MapMarker {
    /// Its name (`Covalex Colony N9MT49`); `None` without one, or when a part
    /// is not in the localization. Names repeat (`Campsite`).
    pub fn display_name(&self, locale: &LocaleHashes<'_>) -> Option<String> {
        let parts: Option<Vec<&str>> = self.name.iter().map(|h| locale.get(*h)).collect();
        parts.filter(|p| !p.is_empty()).map(|p| p.join(" "))
    }
}

/// The cooked placement graph. The [`crate::Universe`] and the place↔socpak /
/// position indices are projected from it.
/// Only `placements` and `hierarchy` are serialized; the indices are rebuilt on load (via a
/// private `ObjectContainersRepr` shadow), so a persisted graph re-`join`s into a
/// [`crate::Universe`] cheaply without re-walking the socpaks.
#[derive(Serialize, Deserialize)]
#[serde(from = "ObjectContainersRepr")]
pub struct ObjectContainers {
    pub(crate) placements: Vec<Placement>,
    /// Socpak → the nodes of its `<Child>` tree, for those that nest or carry
    /// a context.
    pub(crate) hierarchy: HashMap<String, Vec<HierarchyNode>>,
    /// `(socpak, entity GUID) → index in its hierarchy`.
    #[serde(skip)]
    by_node: HashMap<String, HashMap<String, usize>>,
    /// `(socpak, cry) → placement` — anchors the walk per-placement (CryGUIDs are
    /// reused across cloned stations, so bare-cry lookup is ambiguous).
    #[serde(skip)]
    pub(crate) by_sp_key: HashMap<(String, Key), usize>,
    /// `cry → placements` — cross-socpak fallback for parent resolution.
    #[serde(skip)]
    pub(crate) by_key: HashMap<Key, Vec<usize>>,
    /// `nested socpak → the OOC placement that includes it` (socpak-nesting edge).
    #[serde(skip)]
    pub(crate) nest_owner: HashMap<String, usize>,
    /// `StarMapObject GUID → placements realizing it` (1:many). Built post-harvest.
    #[serde(skip)]
    by_starmap: HashMap<Guid, Vec<PlacementId>>,
    /// `mission DataSet CRC → leaf placement`. Built post-harvest.
    #[serde(skip)]
    by_mission_crc: HashMap<u32, PlacementId>,
    /// `realized socpak (objectContainer) → StarMapObjects it backs` (1:many —
    /// reused asteroid-base templates). Built post-harvest. The `place ↔ socpak`
    /// bridge (formerly `LocationContainers`).
    #[serde(skip)]
    by_realized_socpak: HashMap<String, Vec<Guid>>,
    /// `nested socpak → every placement that includes it`, named or not.
    #[serde(skip)]
    by_nests: HashMap<String, Vec<PlacementId>>,
}

/// Serialization shadow: `placements` and `hierarchy` are persisted; indices are recomputed
/// on the way back in via [`ObjectContainers::rebuild_indices`].
#[derive(Serialize, Deserialize)]
struct ObjectContainersRepr {
    placements: Vec<Placement>,
    #[serde(default)]
    hierarchy: HashMap<String, Vec<HierarchyNode>>,
}

impl From<ObjectContainersRepr> for ObjectContainers {
    fn from(repr: ObjectContainersRepr) -> Self {
        let mut g = ObjectContainers {
            placements: repr.placements,
            hierarchy: repr.hierarchy,
            by_node: HashMap::new(),
            by_sp_key: HashMap::new(),
            by_key: HashMap::new(),
            nest_owner: HashMap::new(),
            by_starmap: HashMap::new(),
            by_mission_crc: HashMap::new(),
            by_realized_socpak: HashMap::new(),
            by_nests: HashMap::new(),
        };
        g.rebuild_indices();
        g
    }
}

/// An `objectcontainers/*.socpak` archive entry.
fn is_object_container(name: &str) -> bool {
    let l = name.to_ascii_lowercase().replace('\\', "/");
    l.ends_with(".socpak") && l.contains("objectcontainers")
}

/// What one socpak yields: its placements and what the visitor found.
struct Harvested<T> {
    placements: Vec<Placement>,
    hierarchy: Vec<HierarchyNode>,
    found: Vec<T>,
}

/// Open one socpak's `bytes`, harvest its placements and hand every decoded
/// member to `visit`. `None` (with a warning) when it cannot be read or opened.
fn harvest_socpak<T>(
    bytes: Result<Vec<u8>>,
    sp_norm: &str,
    visit: &impl Fn(&str, &str, &XmlNode) -> Vec<T>,
) -> Option<Harvested<T>> {
    let bytes = match bytes {
        Ok(b) => b,
        Err(e) => {
            warn!(socpak = %sp_norm, error = %e, "skip unreadable socpak");
            return None;
        }
    };
    let mut pak = match Socpak::open(bytes) {
        Ok(p) => p,
        Err(e) => {
            warn!(socpak = %sp_norm, error = %e, "skip unopenable socpak");
            return None;
        }
    };
    // System nav-graph placements live in `.xml` members; decoding every
    // socpak's `.xml` would explode parse time, so gate on `/system/`.
    let allow_xml = sp_norm.contains("/system/");
    let is_system = sp_norm.ends_with("system.socpak");
    let mut out = Harvested {
        placements: Vec::new(),
        hierarchy: Vec::new(),
        found: Vec::new(),
    };
    // The main `.xml` first: its tree names the socpak of entities that do
    // not (`<name>_editor.xml` repeats it).
    let main = sp_norm.rsplit('/').next().unwrap_or_default();
    let main = main.trim_end_matches(".socpak").to_string() + ".xml";
    let is_main = |m: usize| (pak.name(m)).is_some_and(|n| n.eq_ignore_ascii_case(&main));
    let main = (0..pak.len()).find(|&m| is_main(m));
    let mut children: HashMap<String, String> = HashMap::new();
    if let Some(Ok(Some(root))) = main.map(|m| pak.read(m).and_then(|b| decode(&b))) {
        for child in root.find_all("Child") {
            if let (Some(guid), Some(name)) = (child.attr("guid"), child.attr("name"))
                && name.to_ascii_lowercase().ends_with(".socpak")
            {
                children.insert(guid.to_ascii_lowercase(), normalize_socpak_path(name));
            }
        }
        if allow_xml {
            hierarchy(&root, None, &mut out.hierarchy);
        }
    }
    let mut markers: HashMap<String, MapMarker> = HashMap::new();
    let mut positions: HashMap<String, [f64; 3]> = HashMap::new();
    let mut contexts: HashMap<String, Guid> = HashMap::new();
    let mut frames: HashMap<Key, [f64; 4]> = HashMap::new();
    for m in 0..pak.len() {
        let member = pak.name(m).unwrap_or_default();
        let lower = member.to_ascii_lowercase();
        let ok = lower.ends_with(".soc")
            || lower.ends_with(".pla")
            || lower.ends_with(".entxml")
            || lower.ends_with(ObjectContainers::SLOT_SPAWN_POINTS)
            || (allow_xml && lower.ends_with(".xml"));
        if !ok {
            continue;
        }
        let Ok(b) = pak.read(m) else { continue };
        let Ok(Some(root)) = decode(&b) else { continue };
        if is_system && lower.ends_with("system.xml") {
            system_frames(&root, None, &mut frames);
        }
        match root.tag.as_str() {
            "EntityComponentNavPointMetadata" => markers.extend(map_marker(&root)),
            "HierarchicalContextData" => {
                let file = lower.rsplit(['/', '\\']).next().unwrap_or_default();
                let preset = root.attr("preset").and_then(|v| v.parse().ok());
                if let (Some(id), Some(preset)) = (file.strip_suffix(".xml"), preset) {
                    contexts.insert(id.to_string(), preset);
                }
            }
            _ => {}
        }
        if allow_xml && !out.hierarchy.is_empty() {
            positions.extend(root.find_all("Entity").filter_map(|e| {
                let id = e.attr("EntityCryGUID")?.to_ascii_lowercase();
                Some((id, vec3(e.attr("Pos")?)?))
            }));
        }
        harvest(&root, sp_norm, &children, &mut out.placements);
        out.found.extend(visit(sp_norm, &member, &root));
    }
    for p in &mut out.placements {
        p.frame = frames.get(&p.key).copied();
    }
    for node in &mut out.hierarchy {
        node.context = contexts.get(&node.entity_guid).copied();
        node.marker = markers.remove(&node.entity_guid).map(|m| MapMarker {
            position: positions.get(&node.entity_guid).copied(),
            ..m
        });
    }
    // A flat tree without contexts says nothing `nests` does not.
    if (out.hierarchy.iter()).all(|n| n.parent.is_none() && n.context.is_none()) {
        out.hierarchy.clear();
    }
    Some(out)
}

/// List the `<Child>` tree below `node`, parents before their children.
fn hierarchy(node: &XmlNode, parent: Option<usize>, out: &mut Vec<HierarchyNode>) {
    for c in &node.children {
        let guid = (c.tag == "Child").then(|| c.attr("guid")).flatten();
        let Some(guid) = guid else {
            hierarchy(c, parent, out);
            continue;
        };
        out.push(HierarchyNode {
            entity_guid: guid.to_ascii_lowercase(),
            context: None,
            marker: None,
            parent,
        });
        hierarchy(c, Some(out.len() - 1), out);
    }
}

/// An entity's map marker by its `EntityCryGUID`, still without a position.
fn map_marker(root: &XmlNode) -> Option<(String, MapMarker)> {
    let entity = root.find_all("Entity").next()?;
    let point = entity.find_all("NavPoint").next()?;
    let marker = MapMarker {
        starmap: point.attr("StarMapRecordGUID")?.parse().ok()?,
        name: (point.find_all("name"))
            .filter_map(|n| n.attr("hash")?.parse().ok())
            .collect(),
        position: None,
    };
    Some((entity.attr("CryGUID")?.to_ascii_lowercase(), marker))
}

/// Walk a `system.xml`'s `<Child>` tree: every child below a rotated
/// top-level child maps (by the GUID in its `label`) to that child's
/// rotation. The entity `Pos` of such a placement is authored in the
/// top-level child's frame; the game turns it by this rotation. Pyro's
/// `pyrostar` carries −85.23° about Z; starmap.space and Murphy's
/// Navigation Tool place every Pyro container exactly that much round.
fn system_frames(node: &XmlNode, top: Option<[f64; 4]>, out: &mut HashMap<Key, [f64; 4]>) {
    for c in &node.children {
        if c.tag != "Child" {
            system_frames(c, top, out);
            continue;
        }
        match top {
            // A top-level child: its rotation frames everything below it.
            None => {
                let rot = c
                    .attr("rot")
                    .and_then(quat)
                    .filter(|q| (q[0].abs() - 1.0).abs() > 1e-9);
                if rot.is_some() {
                    system_frames(c, rot, out);
                }
            }
            Some(q) => {
                if let Some(key) = c
                    .attr("label")
                    .and_then(|l| l.rsplit_once('{'))
                    .and_then(|(_, g)| std_key(g.trim_end_matches('}')))
                {
                    out.insert(key, q);
                }
                system_frames(c, top, out);
            }
        }
    }
}

/// A `rot` attribute, `w,x,y,z`.
pub(crate) fn quat(raw: &str) -> Option<[f64; 4]> {
    let q: Vec<f64> = raw
        .split(',')
        .filter_map(|v| v.trim().parse().ok())
        .collect();
    (q.len() == 4).then(|| [q[0], q[1], q[2], q[3]])
}

/// `v` turned by the unit quaternion `q` (`w, x, y, z`).
fn rotate(q: [f64; 4], v: [f64; 3]) -> [f64; 3] {
    let (w, u) = (q[0], [q[1], q[2], q[3]]);
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let t = cross(u, v).map(|x| 2.0 * x);
    let ut = cross(u, t);
    [
        v[0] + w * t[0] + ut[0],
        v[1] + w * t[1] + ut[1],
        v[2] + w * t[2] + ut[2],
    ]
}

/// Index every placement entity in one decoded member tree into `out`;
/// `children` is what the socpak's main `.xml` nests, by entity GUID.
fn harvest(
    root: &XmlNode,
    sp_norm: &str,
    children: &HashMap<String, String>,
    out: &mut Vec<Placement>,
) {
    for e in root.find_all("Entity") {
        let class = e.attr("EntityClass").unwrap_or("");
        let Some(disp) = e.attr("EntityCryGUID") else {
            continue;
        };
        let disp = disp.to_ascii_lowercase();
        let Some(key) = cry_key(&disp) else { continue };

        // Optional identity facets — tag-agnostic, never gated on.
        let starmap = first_attr(e, "starmapRecord")
            .filter(|s| !s.starts_with("00000000-"))
            .map(str::to_string);
        let starmap_guid = starmap
            .as_deref()
            .and_then(|s| s.trim().trim_matches(['{', '}']).parse::<Guid>().ok());
        let has_mission = first_attr(e, "template").is_some()
            || e.find_all("MissionLocationParams").next().is_some();

        let nests = e
            .find_all("EntityComponentObjectContainer")
            .next()
            .and_then(|c| c.attr("objectContainer"))
            .map(normalize_socpak_path)
            .or_else(|| children.get(&disp).cloned());
        let owner = e
            .find_all("EntityComponentBaseBuilding")
            .next()
            .and_then(|c| cry_key(c.attr("LocationOwner")?))
            .filter(|k| *k != Key::default());

        // Selection: object-container placements (by class or by an object
        // container component: a Lorville building nests its interior so)
        // + any nav/mission leaf. Deliberately broad but excludes pure
        // geometry (no OC, no facet).
        if !(class.contains("ObjectContainer")
            || nests.is_some()
            || starmap.is_some()
            || has_mission)
        {
            continue;
        }

        let parent = first_attr(e, "parentGUID").and_then(std_key);
        let pos = e.attr("Pos").and_then(vec3);
        let rot = e.attr("Rotate").and_then(quat);
        let orbit = e.find_all("EntityComponentOrbit").next().and_then(|o| {
            let r = o.attr("OrbitalRadius").and_then(|v| v.trim().parse().ok());
            let a = o.attr("OrbitalAngle").and_then(|v| v.trim().parse().ok());
            match (r, a) {
                (Some(radius), Some(angle)) => Some(Orbit { radius, angle }),
                _ => None,
            }
        });

        out.push(Placement {
            key,
            disp,
            socpak: sp_norm.to_string(),
            parent,
            owner,
            slots: slot_config(e),
            nests,
            is_leaf: starmap.is_some() || has_mission,
            starmap,
            starmap_guid,
            name: e.attr("Name").unwrap_or("").to_string(),
            pos,
            rot,
            orbit,
            frame: None,
        });
    }
}

/// `f` over `items` on every core, results in input order. Workers get the
/// main thread's 8 MB stack: decoding deep XML trees recurses.
pub(crate) fn parallel_map<I: Sync, R: Send>(items: &[I], f: impl Fn(&I) -> R + Sync) -> Vec<R> {
    let workers = std::thread::available_parallelism()
        .map_or(1, std::num::NonZeroUsize::get)
        .min(items.len());
    if workers <= 1 {
        return items.iter().map(f).collect();
    }
    let next = AtomicUsize::new(0);
    let mut slots: Vec<Option<R>> = items.iter().map(|_| None).collect();
    std::thread::scope(|s| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                std::thread::Builder::new()
                    .stack_size(8 << 20)
                    .spawn_scoped(s, || {
                        let mut out = Vec::new();
                        loop {
                            let i = next.fetch_add(1, Ordering::Relaxed);
                            let Some(item) = items.get(i) else { break };
                            out.push((i, f(item)));
                        }
                        out
                    })
                    .expect("spawn socpak worker")
            })
            .collect();
        for handle in handles {
            for (i, r) in handle.join().expect("socpak worker panicked") {
                slots[i] = Some(r);
            }
        }
    });
    slots
        .into_iter()
        .map(|r| r.expect("every item mapped"))
        .collect()
}

impl ObjectContainers {
    /// The socpak member (lower-case suffix) listing a container's cooked
    /// harvestable spawn points (`CryGUID`, `tags`, `relativeTransform`);
    /// [`walk`](Self::walk) hands it to its visitor.
    pub const SLOT_SPAWN_POINTS: &str = "metadata/entitycomponentslotspawnpoint.xml";

    /// Cook from a **live** p4k: scan every `objectcontainers/*.socpak`, index
    /// every placement entity. Returns an empty graph for a snapshot-backed
    /// [`AssetSource`] (entry enumeration is live-only).
    pub fn cook(assets: &AssetSource) -> Result<Self> {
        let roots: Vec<String> = assets
            .find(is_object_container)
            .map(|e| normalize_socpak_path(e.name))
            .collect();
        let (graph, _) = Self::walk(assets, &roots, |_, _, _| Vec::<()>::new())?;
        Ok(graph)
    }

    /// Cook only what `roots` reach: harvest each root socpak, then every
    /// socpak its placements nest, level by level, each level read in
    /// parallel. `visit` sees every decoded member (`socpak`, member name,
    /// tree) and what it returns is collected per socpak, so a caller reads
    /// other components in the same pass.
    ///
    /// Roots are socpak paths in any rendering ([`normalize_socpak_path`]).
    /// A nested socpak missing from the archive is skipped. The graph holds
    /// only the reached placements, so projections that need the whole
    /// universe (mission CRCs of unreached places) see less than [`cook`].
    /// Empty for a snapshot-backed [`AssetSource`].
    ///
    /// It reads gigabytes on every core and allocates all the time, which
    /// Windows' own allocator makes the threads wait for: with another
    /// `#[global_allocator]` (mimalloc) the program gets the same in about
    /// half the time.
    ///
    /// [`cook`]: Self::cook
    pub fn walk<T, F>(
        assets: &AssetSource,
        roots: &[String],
        visit: F,
    ) -> Result<(Self, HashMap<String, Vec<T>>)>
    where
        T: Send,
        F: Fn(&str, &str, &XmlNode) -> Vec<T> + Sync,
    {
        Self::walk_levels(assets, roots, usize::MAX, visit)
    }

    /// The star systems (every `*system.socpak`) and `depth` levels of the
    /// socpaks they nest: depth 0 holds the planets, moons, Lagrange
    /// points and jump points with their system-global `Pos`; depth 1 adds
    /// what sits on them (Port Tressler in `stanton4`, the gateway
    /// stations at the jump points). A fraction of [`cook`](Self::cook).
    /// Empty for a snapshot-backed [`AssetSource`].
    pub fn systems(assets: &AssetSource, depth: usize) -> Result<Self> {
        let (graph, _) = Self::systems_with(assets, depth, |_, _, _| Vec::<()>::new())?;
        Ok(graph)
    }

    /// [`systems`](Self::systems), handing every decoded member to `visit`
    /// as [`walk`](Self::walk) does.
    pub(crate) fn systems_with<T, F>(
        assets: &AssetSource,
        depth: usize,
        visit: F,
    ) -> Result<(Self, HashMap<String, Vec<T>>)>
    where
        T: Send,
        F: Fn(&str, &str, &XmlNode) -> Vec<T> + Sync,
    {
        let roots: Vec<String> = assets
            .find(|n| is_object_container(n) && n.to_ascii_lowercase().ends_with("system.socpak"))
            .map(|e| normalize_socpak_path(e.name))
            .collect();
        Self::walk_levels(assets, &roots, depth, visit)
    }

    /// [`walk`](Self::walk), descending at most `depth` levels below the
    /// roots.
    fn walk_levels<T, F>(
        assets: &AssetSource,
        roots: &[String],
        depth: usize,
        visit: F,
    ) -> Result<(Self, HashMap<String, Vec<T>>)>
    where
        T: Send,
        F: Fn(&str, &str, &XmlNode) -> Vec<T> + Sync,
    {
        let entries: HashMap<String, _> = assets
            .find(is_object_container)
            .map(|e| (normalize_socpak_path(e.name), e))
            .collect();
        let mut graph = Self::empty();
        let mut found: HashMap<String, Vec<T>> = HashMap::new();
        if entries.is_empty() {
            warn!("no objectcontainers/*.socpak entries (snapshot-backed source?)");
            return Ok((graph, found));
        }
        let mut seen: HashSet<String> = HashSet::new();
        let mut frontier: Vec<String> = roots
            .iter()
            .map(|r| normalize_socpak_path(r))
            .filter(|r| seen.insert(r.clone()))
            .collect();
        let mut level = 0;
        while !frontier.is_empty() {
            let jobs: Vec<_> = frontier
                .iter()
                .filter_map(|sp| match entries.get(sp) {
                    Some(entry) => Some((sp.as_str(), entry)),
                    None => {
                        debug!(socpak = %sp, "nested socpak not in the archive");
                        None
                    }
                })
                .collect();
            let results = parallel_map(&jobs, |(sp, entry)| {
                harvest_socpak(assets.read_entry(entry), sp, &visit)
            });
            let mut next = Vec::new();
            for ((sp, _), harvested) in jobs.iter().zip(results) {
                let Some(harvested) = harvested else { continue };
                for p in &harvested.placements {
                    if let Some(child) = &p.nests
                        && seen.insert(child.clone())
                    {
                        next.push(child.clone());
                    }
                }
                graph.placements.extend(harvested.placements);
                if !harvested.hierarchy.is_empty() {
                    graph
                        .hierarchy
                        .insert((*sp).to_string(), harvested.hierarchy);
                }
                if !harvested.found.is_empty() {
                    found
                        .entry((*sp).to_string())
                        .or_default()
                        .extend(harvested.found);
                }
            }
            frontier = if level < depth { next } else { Vec::new() };
            level += 1;
        }
        graph.rebuild_indices();
        Ok((graph, found))
    }

    fn empty() -> Self {
        Self {
            placements: Vec::new(),
            hierarchy: HashMap::new(),
            by_node: HashMap::new(),
            by_sp_key: HashMap::new(),
            by_key: HashMap::new(),
            nest_owner: HashMap::new(),
            by_starmap: HashMap::new(),
            by_mission_crc: HashMap::new(),
            by_realized_socpak: HashMap::new(),
            by_nests: HashMap::new(),
        }
    }

    /// Build every lookup index from `self.placements` and `self.hierarchy`. Called after a fresh cook
    /// and after deserialization (the indices are derived, not persisted). Order matters: the containment maps (`by_sp_key` / `by_key` /
    /// `nest_owner`) must exist before the mission-CRC pass, which walks chains.
    fn rebuild_indices(&mut self) {
        self.by_sp_key.clear();
        self.by_key.clear();
        self.nest_owner.clear();
        self.by_starmap.clear();
        self.by_mission_crc.clear();
        self.by_realized_socpak.clear();
        self.by_nests.clear();
        self.by_node = (self.hierarchy.iter())
            .map(|(socpak, nodes)| {
                let ids = nodes.iter().enumerate();
                let ids = ids.map(|(i, n)| (n.entity_guid.clone(), i)).collect();
                (socpak.clone(), ids)
            })
            .collect();

        for (i, p) in self.placements.iter().enumerate() {
            // containment (first-placement-wins, matching the harvest order).
            if let Some(oc) = &p.nests {
                self.nest_owner.entry(oc.clone()).or_insert(i);
                self.by_nests
                    .entry(oc.clone())
                    .or_default()
                    .push(PlacementId(i));
            }
            self.by_sp_key.entry((p.socpak.clone(), p.key)).or_insert(i);
            self.by_key.entry(p.key).or_default().push(i);
            // starmap → placements, and place ↔ realized socpak.
            if let Some(g) = p.starmap_guid {
                self.by_starmap.entry(g).or_default().push(PlacementId(i));
                if let Some(oc) = &p.nests {
                    let bucket = self.by_realized_socpak.entry(oc.clone()).or_default();
                    if !bucket.contains(&g) {
                        bucket.push(g);
                    }
                }
            }
        }
        // mission CRC → leaf; a *named* leaf (has starmapRecord) is the better
        // representative when two leaves collide on a CRC.
        let mut by_crc: HashMap<u32, usize> = HashMap::new();
        for i in 0..self.placements.len() {
            if !self.placements[i].is_leaf {
                continue;
            }
            let Some(crc) = self.chain_crc(&self.chain(i)) else {
                continue;
            };
            match by_crc.entry(crc) {
                std::collections::hash_map::Entry::Vacant(v) => {
                    v.insert(i);
                }
                std::collections::hash_map::Entry::Occupied(mut o) => {
                    if self.placements[*o.get()].starmap.is_none()
                        && self.placements[i].starmap.is_some()
                    {
                        *o.get_mut() = i;
                    }
                }
            }
        }
        self.by_mission_crc = by_crc
            .into_iter()
            .map(|(c, i)| (c, PlacementId(i)))
            .collect();
    }

    /// Walk up from placement `start` to the system OOC, returning the chain of
    /// **placement indices** (root → leaf). Parent = `parentGUID` (preferring the
    /// same socpak), else the OOC whose `objectContainer` nests this socpak.
    pub(crate) fn chain(&self, start: usize) -> Vec<usize> {
        let mut chain = vec![start];
        let mut cur = start;
        let mut seen: HashSet<Key> = HashSet::new();
        seen.insert(self.placements[start].key);
        for _ in 0..24 {
            let e = &self.placements[cur];
            if let Some(pk) = e.parent {
                if seen.contains(&pk) {
                    break;
                }
                let pe = self
                    .by_sp_key
                    .get(&(e.socpak.clone(), pk))
                    .copied()
                    .or_else(|| self.by_key.get(&pk).and_then(|v| v.first().copied()));
                match pe {
                    Some(pe) => {
                        seen.insert(pk);
                        chain.push(pe);
                        cur = pe;
                    }
                    None => break, // parent is the runtime root — not a static entity
                }
            } else if let Some(oe) = self.nest_owner.get(&e.socpak).copied() {
                if seen.contains(&self.placements[oe].key) {
                    break;
                }
                seen.insert(self.placements[oe].key);
                chain.push(oe);
                cur = oe;
            } else {
                break;
            }
        }
        chain.reverse();
        chain
    }

    /// `crc32_ieee(",".join(EntityCryGUID chain))` — the mission DataSet id for a
    /// chain (root → leaf). Chains shorter than 2 have no id.
    pub(crate) fn chain_crc(&self, chain: &[usize]) -> Option<u32> {
        if chain.len() < 2 {
            return None;
        }
        let joined = chain
            .iter()
            .map(|&j| self.placements[j].disp.as_str())
            .collect::<Vec<_>>()
            .join(",");
        Some(crc32_ieee(joined.as_bytes()))
    }

    // ── public navigation (physical containment graph) ───────────────────

    /// Number of indexed placements.
    pub fn len(&self) -> usize {
        self.placements.len()
    }
    pub fn is_empty(&self) -> bool {
        self.placements.is_empty()
    }
    /// The placement behind a handle.
    ///
    /// A `PlacementId` is only meaningful for the `ObjectContainers` that issued
    /// it (via `iter` / `placements_of` / `by_mission_crc` / `chain_of`). Passing
    /// an id from a *different* instance — e.g. a freshly cooked graph vs. a
    /// deserialized snapshot — indexes the wrong slot or panics.
    pub fn get(&self, id: PlacementId) -> &Placement {
        &self.placements[id.0]
    }
    /// Every placement (with its handle).
    pub fn iter(&self) -> impl Iterator<Item = (PlacementId, &Placement)> + '_ {
        self.placements
            .iter()
            .enumerate()
            .map(|(i, p)| (PlacementId(i), p))
    }
    /// Placements realizing a `StarMapObject` (1:many; empty if none).
    pub fn placements_of(&self, starmap: Guid) -> &[PlacementId] {
        self.by_starmap
            .get(&starmap)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }
    /// The leaf placement for a mission DataSet CRC.
    pub fn by_mission_crc(&self, crc: u32) -> Option<PlacementId> {
        self.by_mission_crc.get(&crc).copied()
    }
    /// Distinct realized socpaks (`objectContainer`s) that back ≥1 named location
    /// — the `place ↔ socpak` bridge (formerly `LocationContainers::containers`).
    pub fn realized_socpaks(&self) -> impl Iterator<Item = &str> + '_ {
        self.by_realized_socpak.keys().map(String::as_str)
    }
    /// The `StarMapObject`s a realized socpak backs (1:many for reused templates;
    /// formerly `LocationContainers::locations_in`).
    pub fn locations_in(&self, socpak: &str) -> &[Guid] {
        self.by_realized_socpak
            .get(socpak)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }
    /// Every placement that includes `socpak` (normalized) as its
    /// `objectContainer`, named or not (1:many for reused templates).
    pub fn nesting(&self, socpak: &str) -> &[PlacementId] {
        self.by_nests.get(socpak).map(Vec::as_slice).unwrap_or(&[])
    }
    /// An entity of `socpak` (normalized) and the entities it nests under in
    /// that socpak's authored hierarchy, itself first and outward. Empty when
    /// the socpak nests nothing by itself (most); see [`HierarchyNode`].
    pub fn enclosing(
        &self,
        socpak: &str,
        entity_guid: &str,
    ) -> impl Iterator<Item = &HierarchyNode> + '_ {
        let nodes = self.hierarchy.get(socpak).map_or(&[][..], Vec::as_slice);
        let start = self
            .by_node
            .get(socpak)
            .and_then(|ids| ids.get(entity_guid));
        std::iter::successors(start.map(|&i| &nodes[i]), move |n| {
            n.parent.and_then(|p| nodes.get(p))
        })
    }
    /// Every location with a [`MapMarker`]: the socpak of its map and its
    /// node there.
    pub fn markers(&self) -> impl Iterator<Item = (&str, &HierarchyNode)> + '_ {
        (self.hierarchy.iter()).flat_map(|(socpak, nodes)| {
            let marked = nodes.iter().filter(|n| n.marker.is_some());
            marked.map(move |n| (socpak.as_str(), n))
        })
    }
    /// The `StarMapObject`s the content of `socpak` (normalized) belongs to,
    /// each with how many times the socpak is realized under it: from every
    /// placement that includes it, up through `parentGUID` (else every
    /// placement including the socpak it sits in) to the nearest placement
    /// that names one. A piece of an outpost goes to the outpost
    /// ([`owner_of`](Self::owner_of)), not to the body it stands on. A socpak included twice on the way to a place counts
    /// 2 there, a planet that several maps include (Arena Commander's reuse
    /// the universe's) once. Sorted by GUID; chains deeper than 64 hops are
    /// cut.
    pub fn places_of(&self, socpak: &str) -> Vec<(Guid, usize)> {
        let mut counts: HashMap<Guid, usize> = HashMap::new();
        for site in self.sites_of(socpak) {
            *counts.entry(site.place).or_default() += 1;
        }
        let mut out: Vec<(Guid, usize)> = counts.into_iter().collect();
        out.sort_by_key(|(g, _)| g.to_string());
        out
    }
    /// Every realization of `socpak` (normalized) under a named place: what
    /// [`places_of`](Self::places_of) counts, one by one, each with the
    /// placement standing directly at the place.
    pub fn sites_of(&self, socpak: &str) -> Vec<Site> {
        let mut out = Vec::new();
        // Depth first, so the path to the one at hand is what is left of
        // the last one's.
        let mut path: Vec<PlacementId> = Vec::new();
        let mut stack: Vec<(PlacementId, usize)> =
            self.included(socpak).map(|id| (id, 0)).collect();
        while let Some((id, depth)) = stack.pop() {
            if depth >= 64 {
                continue;
            }
            path.truncate(depth);
            let below = path.last().copied();
            path.push(id);
            let placement = self.get(id);
            if let Some(place) = placement.starmap_guid() {
                out.push(Site {
                    place,
                    outermost: below,
                    path: path.clone(),
                });
                continue;
            }
            match self.owner_of(id).or_else(|| self.parent_entity(id)) {
                Some(parent) => stack.push((parent, depth + 1)),
                None => stack.extend(self.included(placement.socpak()).map(|up| (up, depth + 1))),
            }
        }
        out
    }
    /// [`nesting`](Self::nesting), with the same named entity in several
    /// socpaks once.
    fn included(&self, socpak: &str) -> impl Iterator<Item = PlacementId> + '_ {
        let mut seen: HashSet<(Key, Guid)> = HashSet::new();
        self.nesting(socpak).iter().copied().filter(move |&id| {
            let p = self.get(id);
            p.starmap_guid.is_none_or(|g| seen.insert((p.key, g)))
        })
    }
    /// The named places standing on each named body: body → each
    /// `StarMapObject` placed below it with its offset in the body's frame
    /// ([`anchor_frame`](Self::anchor_frame)). Walks the whole graph; call
    /// it once.
    pub fn places_by_body(&self) -> HashMap<Guid, Vec<(Guid, [f64; 3])>> {
        let mut out: HashMap<Guid, Vec<(Guid, [f64; 3])>> = HashMap::new();
        for (id, placement) in self.iter() {
            if let Some(place) = placement.starmap_guid()
                && let Some((anchor, at)) = self.anchor_frame(id)
                && let Some(body) = self.get(anchor).starmap_guid()
            {
                out.entry(body).or_default().push((place, at));
            }
        }
        out
    }
    /// The place a base-building piece belongs to (`LocationOwner` of its
    /// `EntityComponentBaseBuilding`): the outpost, distribution centre or
    /// other site it was placed for, in the same socpak. `None` without one
    /// or when it names no harvested placement.
    pub fn owner_of(&self, id: PlacementId) -> Option<PlacementId> {
        let p = &self.placements[id.0];
        let owner = self.by_sp_key.get(&(p.socpak.clone(), p.owner?))?;
        Some(PlacementId(*owner)).filter(|o| *o != id)
    }
    /// The socpaks a place consists of, in the place's own frame, for
    /// [`LocationInterior::read`](crate::LocationInterior::read): its own
    /// and those of every piece that names it as its owner
    /// ([`owner_of`](Self::owner_of)) or nests under it in the socpak's
    /// hierarchy ([`enclosing`](Self::enclosing)). Empty for a place without
    /// any.
    ///
    /// The place's frame is its [`position`](Placement::position) and
    /// [`rotation`](Placement::rotation).
    pub fn interior_roots(&self, id: PlacementId) -> Vec<InteriorRoot> {
        let place = self.get(id);
        let at = |p: &Placement| {
            interior::transform(
                p.pos.unwrap_or_default(),
                p.rot.unwrap_or([1.0, 0.0, 0.0, 0.0]),
                [1.0; 3],
            )
        };
        let back = interior::invert(&at(place));
        let own = place.nests.iter().map(|socpak| InteriorRoot {
            name: place.name.clone(),
            slots: self.slots_around(place),
            ..InteriorRoot::new(socpak)
        });
        let nodes = self
            .hierarchy
            .get(&place.socpak)
            .map_or(&[][..], Vec::as_slice);
        // Parents come before their children.
        let mut below: HashSet<&str> = HashSet::from([place.disp.as_str()]);
        for node in nodes {
            if (node.parent).is_some_and(|p| below.contains(nodes[p].entity_guid.as_str())) {
                below.insert(&node.entity_guid);
            }
        }
        let pieces = (self.placements.iter())
            .filter(|p| p.socpak == place.socpak)
            .filter(|p| p.owner == Some(place.key) || below.contains(p.disp.as_str()))
            .filter(|p| p.key != place.key)
            .filter_map(|p| {
                Some(InteriorRoot {
                    socpak: p.nests.clone()?,
                    name: p.name.clone(),
                    slots: self.slots_around(p),
                    transform: interior::compose(&back, &at(p)),
                })
            });
        own.chain(pieces).collect()
    }
    /// The slot config of the nearest placement around `placement` in its
    /// socpak's hierarchy, itself first.
    fn slots_around(&self, placement: &Placement) -> Option<Guid> {
        let around = self.enclosing(&placement.socpak, &placement.disp);
        placement.slots.or_else(|| {
            around.skip(1).find_map(|node| {
                let key = cry_key(&node.entity_guid)?;
                let id = self.by_sp_key.get(&(placement.socpak.clone(), key))?;
                self.placements[*id].slots
            })
        })
    }
    /// The placement's `parentGUID` entity, preferring one in the same socpak;
    /// `None` without a `parentGUID` or when it names no harvested placement.
    pub fn parent_entity(&self, id: PlacementId) -> Option<PlacementId> {
        let p = &self.placements[id.0];
        let pk = p.parent?;
        self.by_sp_key
            .get(&(p.socpak.clone(), pk))
            .copied()
            .or_else(|| self.by_key.get(&pk).and_then(|v| v.first().copied()))
            .map(PlacementId)
    }
    /// The mission DataSet CRC of a placement (its containment-chain id), if it
    /// has one.
    pub fn mission_crc_of(&self, id: PlacementId) -> Option<u32> {
        self.chain_crc(&self.chain(id.0))
    }
    /// Containment chain (root → leaf) as handles.
    pub fn chain_of(&self, id: PlacementId) -> Vec<PlacementId> {
        self.chain(id.0).into_iter().map(PlacementId).collect()
    }
    /// The immediate containment parent of a placement, if any.
    pub fn parent_of(&self, id: PlacementId) -> Option<PlacementId> {
        let c = self.chain(id.0); // root..=leaf(id)
        (c.len() >= 2).then(|| PlacementId(c[c.len() - 2]))
    }

    /// **System-global** position — accumulate `Pos` from the leaf up the
    /// containment chain, stopping at the first `*system.socpak` placement.
    ///
    /// A placement in a `*system.socpak` (a body, moon, Lagrange point) already
    /// carries a system-global `Pos`, with every parent's rotation applied
    /// (microTech's moons hang under a microTech turned 180° about Z in
    /// `system.xml`; their entity `Pos` already accounts for it, and the
    /// orbit components agree). One in a body/loc OC carries a `Pos` local
    /// to its parent's frame. So we add local offsets while walking up, then add
    /// the global base and stop — summing past it would double-count (a moon is
    /// both a `*system.socpak` global *and* a logical child of its planet). Below
    /// the system level, **rotation is ignored** — the error is bounded by a body radius
    /// (hundreds of km) against inter-body distances (billions of m), exact
    /// enough for ordering stops by distance, *not* for precise navigation.
    /// `None` if no level along the way has a `Pos`.
    ///
    /// **Caveat:** if the containment chain never reaches a `*system.socpak`
    /// base (parent unresolvable, or the defensive hop cap fired), the returned
    /// sum is local to the deepest *resolved* frame, not system-global. A
    /// consumer mixing these into one distance ordering should be aware the
    /// frames can differ on broken chains.
    pub fn global_position(&self, id: PlacementId) -> Option<[f64; 3]> {
        let mut acc = [0.0f64; 3];
        let mut any = false;
        for j in self.chain(id.0).into_iter().rev() {
            if let Some(p) = self.placements[j].pos {
                acc[0] += p[0];
                acc[1] += p[1];
                acc[2] += p[2];
                any = true;
            }
            // A *system.socpak placement's Pos is the global base — stop here,
            // turned into the game's frame when its system root is rotated.
            if self.placements[j].socpak.ends_with("system.socpak") {
                if let Some(q) = self.placements[j].frame {
                    acc = rotate(q, acc);
                }
                break;
            }
        }
        any.then_some(acc)
    }

    /// The system-level placement whose frame `id` is authored in, and `id`'s
    /// offset in that frame (its `Pos` summed up to, not including, the
    /// anchor). `None` for a placement that is itself system-level (a body,
    /// moon, Lagrange or jump point) or whose chain never reaches one.
    ///
    /// The offset is exact in the anchor's own frame, so two places under the
    /// same anchor are exactly as far apart as their offsets say, whatever
    /// the body's rotation.
    pub fn anchor_frame(&self, id: PlacementId) -> Option<(PlacementId, [f64; 3])> {
        let chain = self.chain(id.0);
        let anchor = chain
            .iter()
            .rposition(|&j| self.placements[j].socpak.ends_with("system.socpak"))?;
        if anchor + 1 == chain.len() {
            return None;
        }
        let mut local = [0.0f64; 3];
        for &j in &chain[anchor + 1..] {
            if let Some(p) = self.placements[j].pos {
                for (l, v) in local.iter_mut().zip(p) {
                    *l += v;
                }
            }
        }
        Some((PlacementId(chain[anchor]), local))
    }

    /// Placements whose storage key is the `EntityCryGUID` `cry` (any
    /// rendering), across socpaks: cloned containers reuse them.
    pub(crate) fn by_cry(&self, cry: &str) -> impl Iterator<Item = PlacementId> + '_ {
        cry_key(cry)
            .and_then(|k| self.by_key.get(&k))
            .into_iter()
            .flatten()
            .map(|&i| PlacementId(i))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Storage-byte canonicalization must agree for the two renderings of the SAME
    // guid: EntityCryGUID (CryGUID order) vs parentGUID (.NET order).
    #[test]
    fn cry_and_std_canonicalize_equal() {
        let cry = cry_key("4a269932-183e-362d-aacc-188e7debbea9").unwrap();
        let std = std_key("183e362d-9932-4a26-a9be-eb7d8e18ccaa").unwrap();
        assert_eq!(cry, std);
    }

    /// A placement graph as the cook would harvest it, built through serde.
    fn graph(placements: serde_json::Value) -> ObjectContainers {
        serde_json::from_value(serde_json::json!({ "placements": placements })).unwrap()
    }

    fn placement(
        key: u8,
        socpak: &str,
        nests: &str,
        starmap: Option<&str>,
        parent: Option<u8>,
    ) -> serde_json::Value {
        let k = |b: u8| {
            let mut a = [0u8; 16];
            a[0] = b;
            a
        };
        serde_json::json!({
            "key": k(key),
            "disp": format!("{key:08x}-0000-0000-0000-000000000000"),
            "socpak": socpak,
            "parent": parent.map(k),
            "nests": nests,
            "starmap": starmap,
            "starmap_guid": starmap,
            "name": "",
            "pos": null,
            "orbit": null,
            "is_leaf": starmap.is_some(),
        })
    }

    /// A main `.xml`'s tree keeps who nests under whom, whatever wraps the
    /// children.
    #[test]
    fn hierarchy_keeps_the_nesting() {
        let node = |tag: &str, guid: Option<&str>, children| XmlNode {
            tag: tag.into(),
            attrs: guid
                .map(|g| ("guid".into(), g.into()))
                .into_iter()
                .collect(),
            children,
        };
        let tile = node("Child", Some("CC"), vec![]);
        let place = node(
            "Child",
            Some("BB"),
            vec![node("ChildObjectContainers", None, vec![tile])],
        );
        let sector = node("Child", Some("AA"), vec![place]);
        let root = node("ObjectContainer", None, vec![sector]);
        let mut nodes = Vec::new();
        hierarchy(&root, None, &mut nodes);
        let mut g = ObjectContainers::empty();
        g.hierarchy.insert("map.socpak".into(), nodes);
        g.rebuild_indices();
        let g: ObjectContainers =
            serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
        let up = |id| -> Vec<&str> {
            g.enclosing("map.socpak", id)
                .map(|n| n.entity_guid.as_str())
                .collect()
        };
        assert_eq!(up("cc"), ["cc", "bb", "aa"]);
        assert_eq!(up("aa"), ["aa"]);
        assert!(up("dd").is_empty());
    }

    /// A crate socpak placed twice in an unnamed outpost on a named moon
    /// counts 2 there; the outpost itself counts once; a socpak nobody
    /// includes belongs nowhere.
    #[test]
    fn places_of_counts_each_realization() {
        const MOON: &str = "11111111-1111-1111-1111-111111111111";
        let g = graph(serde_json::json!([
            placement(1, "sys.socpak", "moon.socpak", Some(MOON), None),
            placement(2, "moon.socpak", "outpost.socpak", None, None),
            placement(3, "outpost.socpak", "crate.socpak", None, None),
            placement(4, "outpost.socpak", "crate.socpak", None, None),
        ]));
        let moon: Guid = MOON.parse().unwrap();
        assert_eq!(g.places_of("crate.socpak"), [(moon, 2)]);
        assert_eq!(g.places_of("outpost.socpak"), [(moon, 1)]);
        assert!(g.places_of("lost.socpak").is_empty());
        // The same moon entity in an arena's map is no second moon.
        let g = graph(serde_json::json!([
            placement(1, "sys.socpak", "moon.socpak", Some(MOON), None),
            placement(1, "arena.socpak", "moon.socpak", Some(MOON), None),
            placement(2, "moon.socpak", "outpost.socpak", None, None),
        ]));
        assert_eq!(g.places_of("moon.socpak"), [(moon, 1)]);
        assert_eq!(g.places_of("outpost.socpak"), [(moon, 1)]);
    }

    /// A base piece on a moon belongs to the outpost that owns it, though its
    /// parent is the moon; the mission chain keeps to the parent. One whose
    /// owner was not harvested stays with the moon.
    #[test]
    fn a_piece_belongs_to_its_owner() {
        const MOON: &str = "11111111-1111-1111-1111-111111111111";
        const OUTPOST: &str = "22222222-2222-2222-2222-222222222222";
        let owned = |key: u8, owner: u8| {
            let mut k = [0u8; 16];
            k[0] = owner;
            let mut p = placement(key, "moon.socpak", "store.socpak", None, None);
            p["owner"] = serde_json::json!(k);
            p
        };
        let g = graph(serde_json::json!([
            placement(1, "sys.socpak", "moon.socpak", Some(MOON), None),
            placement(2, "moon.socpak", "", Some(OUTPOST), None),
            owned(3, 2),
            owned(4, 9),
        ]));
        let [moon, outpost]: [Guid; 2] = [MOON, OUTPOST].map(|g| g.parse().unwrap());
        assert_eq!(g.places_of("store.socpak"), [(moon, 1), (outpost, 1)]);
        let piece = g.nesting("store.socpak")[0];
        assert_eq!(g.owner_of(piece), Some(PlacementId(1)));
        assert_eq!(g.chain_of(piece), [PlacementId(0), piece]);
    }

    /// An entity without an `objectContainer` nests what the main `.xml`
    /// names for it.
    #[test]
    fn the_child_list_names_a_container() {
        let guid = "46f554e2-0000-0000-0000-000000000000";
        let node = |tag: &str, attrs: &[(&str, &str)], children| XmlNode {
            tag: tag.into(),
            attrs: (attrs.iter())
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            children,
        };
        let base = node(
            "EntityComponentBaseBuilding",
            &[("LocationOwner", "4102112b-0000-0000-0000-000000000000")],
            vec![],
        );
        let root = node(
            "Entities",
            &[],
            vec![node("Entity", &[("EntityCryGUID", guid)], vec![base])],
        );
        let children = HashMap::from([(guid.to_string(), "centre.socpak".to_string())]);
        let mut out = Vec::new();
        harvest(&root, "moon.socpak", &children, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].nests.as_deref(), Some("centre.socpak"));
        assert_eq!(
            out[0].owner,
            cry_key("4102112b-0000-0000-0000-000000000000")
        );
        out.clear();
        harvest(&root, "moon.socpak", &HashMap::new(), &mut out);
        assert!(out.is_empty());
    }

    /// A marker's name is its parts' text; one unknown part and it has none.
    #[test]
    fn a_marker_reads_its_name() {
        let mut map = sc_extract::LocaleMap::new();
        map.set("colony", "Covalex Colony");
        map.set("n9", "N9MT49");
        let marker = |name: &[&str]| MapMarker {
            starmap: Guid::default(),
            name: name.iter().map(|n| crc32_ieee(n.as_bytes())).collect(),
            position: None,
        };
        let names = map.hashes();
        assert_eq!(
            marker(&["colony", "n9"]).display_name(&names).as_deref(),
            Some("Covalex Colony N9MT49")
        );
        assert_eq!(marker(&["colony", "gone"]).display_name(&names), None);
        assert_eq!(marker(&[]).display_name(&names), None);
    }
}
