//! What an item looks like: the render recipe a renderer needs to draw an
//! item the way the game's inventory does, without hand-written tables.
//!
//! - [`Visuals`]: per item record, the geometry variants with their material
//!   and tint palette, the skin tag selecting among them, the item ports with
//!   their attach helpers, and the default loadout.
//! - [`Palettes`]: the `TintPaletteTree` records the recipes point at.
//! - [`InventoryView`]: how the inventory presents an item (orientation
//!   offset, light rig) and the size of its grid cell.
//! - [`Garments`]: what worn items cover, and which of their mesh pieces an
//!   [`Outfit`] hides.
//! - [`Visuals::scene`]: an item assembled for drawing, with what is
//!   attached to it ([`Scene`]); [`Visuals::mounted_scene`]: an entity with
//!   what is installed on it (a vehicle and its loadout).
//!
//! Geometry files are paths into `Data.p4k`; reading them is
//! `sc_extract::{MeshGeometry, Material, CharacterDefinition, Skeleton}`.
//!
//! ```no_run
//! use sc_extract::{AssetConfig, AssetData, AssetSource, Datacore, RecordCollection};
//! use sc_items::Items;
//! use sc_items_visuals::{Palettes, Visuals};
//!
//! let install = sc_discovery::discover_primary()?;
//! let assets = AssetSource::from_install(&install)?;
//! let data = AssetData::extract(&assets, &AssetConfig::standard())?;
//! let datacore = Datacore::parse(&assets, &data)?;
//! let items = Items::build(datacore.records());
//! let visuals = Visuals::build(&datacore, &items);
//! let palettes = Palettes::build(&datacore);
//! for (guid, v) in visuals.iter().take(3) {
//!     let look = v.look(&[]);
//!     println!("{guid}: {:?}", look.map(|l| l.geometry));
//! }
//! # let _ = palettes;
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod garments;
mod headwear;
mod inventory;
mod palette;
mod scene;

use std::collections::HashMap;

use sc_extract::generated::RecordLookup;
use sc_extract::generated::{
    DataForgeComponentParamsPtr, ESuggestedFOVMode, EntityClassDefinition, Handle, QuatT,
    SGeometryNodeParams, SItemPortDefAttachmentImplementationBasePtr,
    SItemPortLoadoutBaseParamsPtr, SItemPortLoadoutEntryParams, SMaterialNodeParams,
    SuggestedFOVSetup, TintPaletteRef,
};
use sc_extract::{AssetIndexBuilder, DataPools, Datacore, Guid, RecordStore};
use sc_items::Items;
use serde::{Deserialize, Serialize};
use tracing::{debug, warn};

pub use garments::{
    Garment, GarmentZone, Garments, Outfit, PortCondition, ZoneCondition, ZoneState,
};
pub use headwear::Headwear;
pub use inventory::{InventoryView, LightRig, RigLight};
pub use palette::{Palette, PaletteEntry, Palettes};
pub use sc_extract::RecordCollection;
pub use scene::{
    Attached, Attachment, Body, MAX_DEPTH, Offset, Part, Piece, Scene, SceneNote, ang3_quaternion,
};

/// One item's render recipe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Visual {
    /// The entity's tags (`EntityClassDefinition.tags`); inventory tables
    /// match on them (`ItemCategory.requiredTag`).
    pub tags: Vec<Guid>,
    /// `SGeometryResourceParams.Geometry`: the base geometry and its tagged
    /// variants.
    pub geometry: Option<GeometryNode>,
    /// `SGeometryResourceParams.Material`: a material / palette applied to
    /// the whole item, with tagged variants.
    pub material: Option<MaterialNode>,
    /// `SCItemWeaponComponentParams.geometryTags`: the tag a skin record
    /// selects its variant with (`Sf01`); empty for the base item.
    pub geometry_tags: String,
    /// `SItemPortContainerComponentParams.ports`.
    pub ports: Vec<Port>,
    /// `SEntityComponentDefaultLoadoutParams`: what the item ships with.
    pub default_loadout: Vec<LoadoutEntry>,
    /// `AttachDef.inventoryOccupancyFixedGridDimensionsUIV4`: the inventory
    /// cell in grid units (width, height).
    pub grid: Option<[u32; 2]>,
    /// `SAnimationControllerParams.AnimationDatabase`: the Mannequin `.adb`
    /// that picks the item's clips, relative to
    /// [`sc_extract::AnimationDatabase::ROOT`]
    /// ([`AnimationDatabase::record_path`](sc_extract::AnimationDatabase::record_path)).
    pub animation_database: Option<String>,
    /// What a seat tells the character sitting in it; `None` for items
    /// that are not seats.
    pub seat: Option<Seat>,
    /// What headgear does to the hair under it; `None` for everything else.
    #[serde(default)]
    pub headwear: Option<Headwear>,
}

/// A seat's `SCItemSeatParams`, with the Mannequin tag its item carries.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Seat {
    /// `actorAttachment.boneName`: the node of the seat's geometry a seated
    /// character attaches to (`pos_sit_pilot`).
    pub actor_bone: Option<String>,
    /// `controlTemplate`: the fragment tag the character's `SeatState`
    /// options are chosen by (`ctrl_DualStick_pedals`).
    pub control_template: String,
    /// `SAttachableComponentParams.AttachDef.mannequinTags.mannequinClassTag`:
    /// the tag that routes the character's seat fragments to a seat's own
    /// Mannequin database (`ESPR_Talon_Seat`); empty when it has none.
    pub class_tag: String,
    /// `seatFOV`: the vertical FOV the seat asks the player's view for
    /// (`SuggestedFOVSetup`); `None` when it asks for none. LIVE 4.10: one
    /// setup, 60° `ApplyIfBigger`, on 419 of 614 seats (`seat_fov_probe`
    /// in `sc-vehicles`, which also has the rule that turns it into the
    /// rendered FOV).
    pub fov: Option<FovRequest>,
}

/// A seat's request for the player's vertical FOV (`SuggestedFOVSetup`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FovRequest {
    /// `suggestedFOV`: vertical, degrees.
    pub fov: f32,
    /// `mode`: how it combines with the player's own FOV.
    pub mode: FovMode,
}

/// How a seat's FOV request combines with the player's own setting
/// (`ESuggestedFOVMode`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FovMode {
    /// `SuggestedFOVMode_None`: no request.
    None,
    /// `SuggestedFOVMode_ForceAlways`.
    ForceAlways,
    /// `SuggestedFOVMode_ApplyIfBigger`: the larger of the two wins.
    ApplyIfBigger,
    /// `SuggestedFOVMode_ApplyIfLower`.
    ApplyIfLower,
    /// A value this crate does not know, as the DCB spells it.
    Unrecognized(String),
}

/// An `SGeometryNodeParams`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GeometryNode {
    /// Space-separated tags this variant is selected by; empty on the base.
    pub tags: String,
    /// `.cdf` / `.cga` / `.cgf` / `.skin`.
    pub geometry: Option<String>,
    /// `.mtl`; `None` keeps the parent's (or the geometry's own `MtlName`).
    pub material: Option<String>,
    pub palette: Option<PaletteRef>,
    pub variants: Vec<GeometryNode>,
}

/// An `SMaterialNodeParams`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MaterialNode {
    pub tags: String,
    pub material: Option<String>,
    pub palette: Option<PaletteRef>,
    pub variants: Vec<MaterialNode>,
}

/// A `TintPaletteRef`: a `TintPaletteTree` record, optionally one of its
/// children by name. (`SwizzleOverride` is not modelled: no item record
/// sets it.)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaletteRef {
    pub record: Guid,
    /// Child palette name (`accent_a`); empty for the root.
    pub child: String,
}

/// An item port and where an attached item goes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Port {
    /// `SItemPortDef.Name` (`magazine_attach`, `$slot_rifle_1`). Inventory
    /// dumps identify a child's port by crc32c of this name.
    pub name: String,
    /// The helper the child attaches to: a skeleton bone or a geometry node
    /// of this item (`magAttach`). A port attaches its child to a bone, as an
    /// entity of its own (the barrel and power array of a ship gun) or as a
    /// static object; each names the helper the same way. `None` for a
    /// [`skinned`](Self::skinned) port and where the record names none.
    pub helper: Option<String>,
    /// The helper's `Offset`.
    pub offset: Transform,
    /// `ItemOffsetHelperName`: the attached item's own helper (bone or node)
    /// that meets this port's helper, instead of the item's origin. A
    /// backpack's stocked-weapon ports name `attach_offset_right_01` /
    /// `attach_offset_left_01` on the weapon.
    pub item_offset_helper: Option<String>,
    /// `SItemPortDefAttachmentImplementationSkin`: the attached item is
    /// skinned to this item's skeleton, so in bind pose it sits at this
    /// item's origin (a body's head, a head's hair, eyes and piercings).
    pub skinned: bool,
    /// `Flags`, space-separated as authored. Besides engine flags
    /// (`uneditable`, `invisible`) they name geometry variants for the
    /// attached item: a player head's `Eyes_ItemPort` says `Protos_Head`,
    /// which picks the eyes' `Protos_head` sub-geometry.
    pub flags: String,
}

/// A `QuatT` as authored: position, then `Ang3` rotation in degrees.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Transform {
    pub position: [f32; 3],
    pub rotation: [f32; 3],
}

/// One `SItemPortLoadoutEntryParams` of a default loadout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoadoutEntry {
    pub port: String,
    /// The attached item's record; `None` when the entry is empty or names
    /// no record that exists.
    pub item: Option<Guid>,
    /// The entry's own nested loadout (for the attached item's ports).
    pub children: Vec<LoadoutEntry>,
}

/// A resolved look: one geometry with the material and palette that go with
/// it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Look {
    pub geometry: String,
    pub material: Option<String>,
    pub palette: Option<PaletteRef>,
}

impl Visual {
    /// The look for the item's own [`Visual::geometry_tags`] plus `extra`
    /// tags (e.g. `inventoryStoredEntity`).
    ///
    /// Starting at the base geometry node, the first variant whose tags are
    /// all requested is entered, repeatedly; each entered node overrides the
    /// geometry, material and palette it sets. A palette still unset then
    /// comes from the material node, walked the same way. Verified on the
    /// P4-AR "Star Kitten" (`Sf01`: own material and palette), LH86
    /// "Takahashi Racing" (base material, own palette) and the Bosco rack
    /// (palette only on the material node).
    pub fn look(&self, extra: &[&str]) -> Option<Look> {
        let mut wanted: Vec<String> = self
            .geometry_tags
            .split_whitespace()
            .chain(extra.iter().flat_map(|t| t.split_whitespace()))
            .map(str::to_ascii_lowercase)
            .collect();
        wanted.dedup();
        let selected = |tags: &str| {
            let tags: Vec<_> = tags.split_whitespace().collect();
            !tags.is_empty()
                && tags
                    .iter()
                    .all(|t| wanted.iter().any(|w| w.eq_ignore_ascii_case(t)))
        };

        let mut node = self.geometry.as_ref()?;
        let mut geometry = node.geometry.clone();
        let mut material = node.material.clone();
        let mut palette = node.palette.clone();
        while let Some(v) = node.variants.iter().find(|v| selected(&v.tags)) {
            node = v;
            geometry = node.geometry.clone().or(geometry);
            material = node.material.clone().or(material);
            palette = node.palette.clone().or(palette);
        }
        if let Some(mut m) = self.material.as_ref() {
            let mut m_material = m.material.clone();
            let mut m_palette = m.palette.clone();
            while let Some(v) = m.variants.iter().find(|v| selected(&v.tags)) {
                m = v;
                m_material = m.material.clone().or(m_material);
                m_palette = m.palette.clone().or(m_palette);
            }
            material = material.or(m_material);
            palette = palette.or(m_palette);
        }
        Some(Look {
            geometry: geometry?,
            material,
            palette,
        })
    }

    /// The port named `name` (case-insensitive, as the game matches them).
    pub fn port(&self, name: &str) -> Option<&Port> {
        self.ports
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(name))
    }
}

fn add_geometry_files(node: &GeometryNode, index: &mut AssetIndexBuilder) {
    if let Some(geometry) = &node.geometry {
        index.add_model(geometry);
    }
    if let Some(material) = &node.material {
        index.add_material(material);
    }
    for variant in &node.variants {
        add_geometry_files(variant, index);
    }
}

fn add_material_files(node: &MaterialNode, index: &mut AssetIndexBuilder) {
    if let Some(material) = &node.material {
        index.add_material(material);
    }
    for variant in &node.variants {
        add_material_files(variant, index);
    }
}

/// Every item's and vehicle's [`Visual`], keyed by `EntityClassDefinition`
/// GUID. Covers the [`Items`] and the vehicle entities
/// (`VehicleComponentParams`) that carry `SGeometryResourceParams`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Visuals {
    by_guid: HashMap<Guid, Visual>,
}

impl Visuals {
    /// The empty collection.
    pub fn new() -> Self {
        Self::default()
    }

    pub fn build(datacore: &Datacore, items: &Items) -> Self {
        let store = datacore.records();
        let pools = &store.pools;
        let ecds = &store.records.multi_feature.entity_class_definition;
        let names = class_names(datacore);
        let mut by_guid = HashMap::new();
        for (&guid, &handle) in ecds {
            let Some(ecd) = handle.get(pools) else {
                continue;
            };
            if items.get(&guid).is_none() && !is_vehicle(ecd) {
                continue;
            }
            if let Some(v) = visual(ecd, store, &names) {
                debug!(%guid, "visual");
                by_guid.insert(guid, v);
            }
        }
        Self { by_guid }
    }

    /// List every file these recipes can draw from, for a cooked
    /// [`AssetIndex`](sc_extract::AssetIndex): geometry with its streams and
    /// detail levels, `.cdf` assemblies with their parts, and materials.
    pub fn add_files(&self, index: &mut AssetIndexBuilder) {
        for visual in self.by_guid.values() {
            if let Some(node) = &visual.geometry {
                add_geometry_files(node, index);
            }
            if let Some(node) = &visual.material {
                add_material_files(node, index);
            }
        }
    }
}

impl RecordCollection for Visuals {
    type Item = Visual;

    fn get(&self, guid: &Guid) -> Option<&Visual> {
        self.by_guid.get(guid)
    }

    fn len(&self) -> usize {
        self.by_guid.len()
    }

    fn iter(&self) -> impl Iterator<Item = (&Guid, &Visual)> + '_ {
        self.by_guid.iter()
    }
}

// ── extraction ──────────────────────────────────────────────────────────────

fn visual(
    ecd: &EntityClassDefinition,
    store: &RecordStore,
    names: &HashMap<String, Guid>,
) -> Option<Visual> {
    let pools = &store.pools;
    let mut geometry_params = None;
    let mut ports = Vec::new();
    let mut default_loadout = Vec::new();
    let mut geometry_tags = String::new();
    let mut grid = None;
    let mut animation_database = None;
    let mut seat: Option<Seat> = None;
    let mut class_tag = String::new();
    let mut headwear = None;
    for c in &ecd.components {
        match c {
            DataForgeComponentParamsPtr::SGeometryResourceParams(h) => {
                geometry_params = geometry_params.or(h.get(pools));
            }
            DataForgeComponentParamsPtr::SItemPortContainerComponentParams(h) => {
                if let Some(pc) = h.get(pools) {
                    ports.extend(pc.ports.iter().filter_map(|p| port(*p, pools)));
                }
            }
            DataForgeComponentParamsPtr::SEntityComponentDefaultLoadoutParams(h) => {
                if let Some(l) = h.get(pools) {
                    default_loadout = loadout(l.loadout.as_ref(), pools, names);
                }
            }
            DataForgeComponentParamsPtr::SCItemWeaponComponentParams(h) => {
                if let Some(w) = h.get(pools) {
                    geometry_tags = w.geometry_tags.clone();
                }
            }
            DataForgeComponentParamsPtr::SAttachableComponentParams(h) => {
                let def = h
                    .get(pools)
                    .and_then(|a| a.attach_def)
                    .and_then(|d| d.get(pools));
                class_tag = def
                    .and_then(|d| d.mannequin_tags)
                    .and_then(|t| t.get(pools))
                    .map(|t| t.mannequin_class_tag.clone())
                    .unwrap_or_default();
                grid = def
                    .and_then(|d| d.inventory_occupancy_fixed_grid_dimensions_uiv4)
                    .and_then(|v| v.get(pools))
                    .filter(|v| v.x >= 1.0 && v.y >= 1.0)
                    .map(|v| [v.x as u32, v.y as u32]);
            }
            DataForgeComponentParamsPtr::SCItemSeatParams(h) => {
                if let Some(params) = h.get(pools) {
                    seat = Some(Seat {
                        actor_bone: params
                            .actor_attachment
                            .and_then(|a| a.get(pools))
                            .and_then(|a| non_empty(&a.bone_name)),
                        control_template: params.control_template.clone(),
                        class_tag: String::new(),
                        fov: params.seat_fov.and_then(|g| fov_request(&g, store)),
                    });
                }
            }
            DataForgeComponentParamsPtr::SCItemClothingParams(h) => {
                headwear = headwear.or_else(|| Headwear::read(h.get(pools)?, pools));
            }
            DataForgeComponentParamsPtr::SAnimationControllerParams(h) => {
                animation_database = animation_database
                    .or_else(|| h.get(pools).and_then(|a| non_empty(&a.animation_database)));
            }
            _ => {}
        }
    }
    if let Some(seat) = &mut seat {
        seat.class_tag = class_tag;
    }
    let params = geometry_params?;
    Some(Visual {
        tags: ecd.tags.clone(),
        geometry: params.geometry.and_then(|h| geometry_node(h, pools)),
        material: params.material.and_then(|h| material_node(h, pools)),
        geometry_tags,
        ports,
        default_loadout,
        grid,
        animation_database,
        seat,
        headwear,
    })
}

fn fov_request(guid: &Guid, store: &RecordStore) -> Option<FovRequest> {
    let s = SuggestedFOVSetup::lookup(&store.records, guid)?.get(&store.pools)?;
    let mode = match &s.mode {
        ESuggestedFOVMode::SuggestedFOVMode_None => FovMode::None,
        ESuggestedFOVMode::SuggestedFOVMode_ForceAlways => FovMode::ForceAlways,
        ESuggestedFOVMode::SuggestedFOVMode_ApplyIfBigger => FovMode::ApplyIfBigger,
        ESuggestedFOVMode::SuggestedFOVMode_ApplyIfLower => FovMode::ApplyIfLower,
        other => FovMode::Unrecognized(other.as_dcb_str().to_string()),
    };
    Some(FovRequest {
        fov: s.suggested_fov,
        mode,
    })
}

fn non_empty(s: &str) -> Option<String> {
    (!s.is_empty()).then(|| s.to_string())
}

fn geometry_node(h: Handle<SGeometryNodeParams>, pools: &DataPools) -> Option<GeometryNode> {
    let n = h.get(pools)?;
    let data = n.geometry.and_then(|d| d.get(pools));
    Some(GeometryNode {
        tags: n.tags.clone(),
        geometry: data
            .and_then(|d| d.geometry)
            .and_then(|g| g.get(pools))
            .and_then(|g| non_empty(&g.path)),
        material: data
            .and_then(|d| d.material)
            .and_then(|m| m.get(pools))
            .and_then(|m| non_empty(&m.path)),
        palette: data
            .and_then(|d| d.palette)
            .and_then(|p| palette_ref(p, pools)),
        variants: n
            .sub_geometry
            .iter()
            .filter_map(|v| geometry_node(*v, pools))
            .collect(),
    })
}

fn material_node(h: Handle<SMaterialNodeParams>, pools: &DataPools) -> Option<MaterialNode> {
    let n = h.get(pools)?;
    Some(MaterialNode {
        tags: n.tags.clone(),
        material: n
            .material
            .and_then(|m| m.get(pools))
            .and_then(|m| non_empty(&m.path)),
        palette: n.palette.and_then(|p| palette_ref(p, pools)),
        variants: n
            .material_variants
            .iter()
            .filter_map(|v| material_node(*v, pools))
            .collect(),
    })
}

fn palette_ref(h: Handle<TintPaletteRef>, pools: &DataPools) -> Option<PaletteRef> {
    let r = h.get(pools)?;
    Some(PaletteRef {
        record: r.root_record?,
        child: r.child_path.clone(),
    })
}

fn transform(h: Option<Handle<QuatT>>, pools: &DataPools) -> Transform {
    let Some(q) = h.and_then(|h| h.get(pools)) else {
        return Transform::default();
    };
    Transform {
        position: q
            .position
            .and_then(|p| p.get(pools))
            .map_or([0.0; 3], |p| [p.x, p.y, p.z]),
        rotation: q
            .rotation
            .and_then(|r| r.get(pools))
            .map_or([0.0; 3], |r| [r.x, r.y, r.z]),
    }
}

fn port(h: Handle<sc_extract::generated::SItemPortDef>, pools: &DataPools) -> Option<Port> {
    let p = h.get(pools)?;
    use SItemPortDefAttachmentImplementationBasePtr as Kind;
    let node = match &p.attachment_implementation {
        Some(Kind::SItemPortDefAttachmentImplementationBone(b)) => {
            b.get(pools).and_then(|b| b.helper)
        }
        Some(Kind::SItemPortDefAttachmentImplementationEntity(e)) => {
            e.get(pools).and_then(|e| e.helper)
        }
        Some(Kind::SItemPortDefAttachmentImplementationStatObj(o)) => {
            o.get(pools).and_then(|o| o.helper)
        }
        _ => None,
    };
    let helper = node
        .and_then(|n| n.get(pools))
        .and_then(|n| n.helper)
        .and_then(|h| h.get(pools));
    let skinned = matches!(
        p.attachment_implementation,
        Some(Kind::SItemPortDefAttachmentImplementationSkin(_))
    );
    Some(Port {
        name: p.name.clone(),
        skinned,
        flags: p.flags.clone(),
        helper: helper.and_then(|h| non_empty(&h.name)),
        offset: helper.map_or_else(Transform::default, |h| transform(h.offset, pools)),
        item_offset_helper: helper.and_then(|h| non_empty(&h.item_offset_helper_name)),
    })
}

fn loadout(
    l: Option<&SItemPortLoadoutBaseParamsPtr>,
    pools: &DataPools,
    names: &HashMap<String, Guid>,
) -> Vec<LoadoutEntry> {
    match l {
        Some(SItemPortLoadoutBaseParamsPtr::SItemPortLoadoutManualParams(h)) => h
            .get(pools)
            .map(|m| {
                m.entries
                    .iter()
                    .filter_map(|e| e.get(pools))
                    .map(|e| loadout_entry(e, pools, names))
                    .collect()
            })
            .unwrap_or_default(),
        // Record / XML / outfit loadouts are not item icons' business yet.
        Some(_) | None => Vec::new(),
    }
}

fn loadout_entry(
    e: &SItemPortLoadoutEntryParams,
    pools: &DataPools,
    names: &HashMap<String, Guid>,
) -> LoadoutEntry {
    // Typed reference first. About half of all entries name the class by
    // record name only (`entityClassName`, reference empty), so the name is
    // the fallback; it is an EntityClassDefinition record name, matched
    // case-insensitively as the game's class registry does.
    let item = e.entity_class_reference.or_else(|| {
        if e.entity_class_name.is_empty() {
            return None;
        }
        let hit = names
            .get(&e.entity_class_name.to_ascii_lowercase())
            .copied();
        if hit.is_none() {
            warn!(
                class = %e.entity_class_name,
                port = %e.item_port_name,
                "default loadout names a class with no EntityClassDefinition record"
            );
        }
        hit
    });
    LoadoutEntry {
        port: e.item_port_name.clone(),
        item,
        children: loadout(e.loadout.as_ref(), pools, names),
    }
}

/// Lower-cased `EntityClassDefinition` record name → GUID, for the loadout
/// entries that name their class instead of referencing it.
fn is_vehicle(ecd: &EntityClassDefinition) -> bool {
    ecd.components
        .iter()
        .any(|c| matches!(c, DataForgeComponentParamsPtr::VehicleComponentParams(_)))
}

fn class_names(datacore: &Datacore) -> HashMap<String, Guid> {
    datacore
        .db()
        .all_records()
        .filter(|r| r.type_name() == Some("EntityClassDefinition"))
        .filter_map(|r| {
            let name = r.name()?;
            let short = name.split_once('.').map_or(name, |(_, n)| n);
            Some((short.to_ascii_lowercase(), r.id()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(
        tags: &str,
        geometry: Option<&str>,
        material: Option<&str>,
        palette: Option<u8>,
    ) -> GeometryNode {
        GeometryNode {
            tags: tags.into(),
            geometry: geometry.map(Into::into),
            material: material.map(Into::into),
            palette: palette.map(|b| PaletteRef {
                record: Guid::from_bytes([b; 16]),
                child: String::new(),
            }),
            variants: Vec::new(),
        }
    }

    fn visual(geometry: GeometryNode, material: Option<MaterialNode>, tags: &str) -> Visual {
        Visual {
            tags: Vec::new(),
            geometry: Some(geometry),
            material,
            geometry_tags: tags.into(),
            ports: Vec::new(),
            default_loadout: Vec::new(),
            grid: None,
            animation_database: None,
            seat: None,
            headwear: None,
        }
    }

    #[test]
    fn skin_tag_selects_variant_and_inherits_unset_fields() {
        let mut base = node("", Some("w.cdf"), None, Some(1));
        base.variants
            .push(node("Sf01", Some("w.cdf"), Some("w_sf01.mtl"), Some(2)));
        base.variants.push(node("Pink01", None, None, Some(3)));
        let look = visual(base.clone(), None, "Sf01").look(&[]).unwrap();
        assert_eq!(look.material.as_deref(), Some("w_sf01.mtl"));
        assert_eq!(look.palette.unwrap().record, Guid::from_bytes([2; 16]));
        let look = visual(base.clone(), None, "pink01").look(&[]).unwrap();
        assert_eq!(look.geometry, "w.cdf");
        assert_eq!(look.material, None);
        assert_eq!(look.palette.unwrap().record, Guid::from_bytes([3; 16]));
        let look = visual(base, None, "").look(&[]).unwrap();
        assert_eq!(look.palette.unwrap().record, Guid::from_bytes([1; 16]));
    }

    #[test]
    fn material_node_palette_fills_in() {
        let m = MaterialNode {
            tags: String::new(),
            material: None,
            palette: Some(PaletteRef {
                record: Guid::from_bytes([9; 16]),
                child: String::new(),
            }),
            variants: Vec::new(),
        };
        let look = visual(node("", Some("rack.cga"), None, None), Some(m), "")
            .look(&[])
            .unwrap();
        assert_eq!(look.palette.unwrap().record, Guid::from_bytes([9; 16]));
    }

    #[test]
    fn multi_tag_variant_needs_every_tag() {
        let mut base = node("", Some("crate.cgf"), None, None);
        base.variants.push(node(
            "Male inventoryStoredEntity",
            Some("armor.skin"),
            None,
            None,
        ));
        let v = visual(base, None, "");
        assert_eq!(v.look(&["Male"]).unwrap().geometry, "crate.cgf");
        assert_eq!(
            v.look(&["Male", "inventoryStoredEntity"]).unwrap().geometry,
            "armor.skin"
        );
    }
}
