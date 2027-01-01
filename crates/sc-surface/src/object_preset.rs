//! `libs/objectpresets/**.opr`: what grows and lies on a kind of ground.

use std::collections::HashMap;

use sc_extract::{
    AssetSource, Error, Guid, Mesh, MeshNode, RecordCollection, Result, node_transforms,
};
use serde::{Deserialize, Serialize};
use tracing::info;

/// Models with the places of a fixed layout, and how many there can be of both.
const LAYOUTS: &str = "Data/objects/planets/helper_01/opr_offset_";
const MOST: usize = 100;

/// One object preset file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ObjectPreset {
    /// The file's own GUID, which [`GroundType::objects`](crate::GroundType)
    /// names it by. Not a DataCore record.
    pub guid: Guid,
    /// Its archive path without `Data`, lower-case, with forward slashes:
    /// how records name it.
    pub path: String,
    /// What it strews. One group at most stands at a point.
    #[serde(default)]
    pub groups: Vec<ObjectGroup>,
}

/// Rocks or plants that stand together around one point.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ObjectGroup {
    /// The game's own name for it, not one to show.
    pub name: String,
    /// In percent, when it is its turn.
    pub chance: f64,
    /// Lowest and highest ground over the sea it stands on, m. Only on a body
    /// with a sea.
    pub heights: [f64; 2],
    /// Range of the ecosystem's growth map it stands in, 0..1.
    pub growth: [f64; 2],
    /// It stands on bare rock, and only there. Every other group stands only
    /// where there is none.
    pub on_rock: bool,
    /// Moves the slope bare rock begins at for this group.
    pub rock_offset: f64,
    /// Number of a fixed layout its things stand in, in place of a random
    /// one: [`ObjectPresets::layout`].
    pub layout: Option<u32>,
    /// The game shows up to this [`ObjectRecipe::level`] the group's single
    /// things, and from the next one on its [`cluster`](ObjectRecipe::cluster).
    #[serde(default)]
    pub swap_level: Option<u8>,
    /// Large things. Most groups have either these or ground cover, some only
    /// decals or sounds, which are not read.
    pub objects: Vec<ObjectRecipe>,
    /// Grass, pebbles and other small things.
    pub ground_cover: Vec<GroundCoverRecipe>,
    /// Slopes the ground cover grows on: 1 minus the cosine of the ground's
    /// angle to the horizontal.
    pub cover_slope: [f64; 2],
    /// The ground cover lies on the sea, and only there.
    pub cover_on_sea: bool,
}

/// A small model and how it is put on the ground.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroundCoverRecipe {
    /// Archive path of the `.cgf`.
    pub model: String,
    /// Material in place of the model's own: an archive path without `.mtl`.
    pub material: Option<String>,
    /// How many stand around one point.
    pub count: u32,
    /// The game's number for how far it shows the model, 5 to 255 and mostly
    /// 20. What that is in metres is not known.
    pub view_distance: u8,
    /// Smallest and largest, as a multiple of the model.
    pub scale: [f64; 2],
    /// None where the ground within 3.75 m is further off a plane, m.
    pub(crate) unevenness: f64,
    pub(crate) raise: f64,
    /// At most from the point along both axes, m.
    pub(crate) offset: f64,
    /// Square on the ground, not upright.
    pub(crate) leans: bool,
}

/// A model and how it is put on the ground.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ObjectRecipe {
    /// Archive path of the `.cgf`.
    pub model: String,
    /// Material in place of the model's own: an archive path without `.mtl`.
    pub material: Option<String>,
    /// How many stand around one point.
    pub count: u32,
    /// How far the game shows it, 0 to 10: up to (level + 1) times the distance
    /// that its setting `w_planetsideScatterLevelDist` says, 750 to 2,500 m by
    /// the quality chosen, and nothing beyond 10 times. 0 and 1 are shrubs and
    /// small rocks (three of four recipes), 5 to 8 trees and cliffs, 10
    /// landmarks.
    pub level: u8,
    /// How long the game keeps its finer models, in percent: a level of detail
    /// holds until its triangles, by the root of their mean size, times this
    /// are smaller than `e_LodFaceAreaTargetSize` (1.2 to 3 by the quality
    /// chosen) in 1,080ths of the distance.
    #[serde(default = "whole")]
    pub lod_ratio: u8,
    /// Smallest and largest, as a multiple of the model.
    pub scale: [f64; 2],
    /// One model of all its group's things together, which the game shows from
    /// afar in place of them.
    #[serde(default)]
    pub cluster: bool,
    pub(crate) placement: Placement,
}

fn whole() -> u8 {
    100
}

/// How a thing stands. Angles in degrees, lengths in metres.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Placement {
    /// Least and most from the point, along both axes.
    pub(crate) offset: [f64; 2],
    pub(crate) raise: [f64; 2],
    /// Range of the random turn.
    pub(crate) turn: f64,
    /// Of the random turn of a whole fixed layout.
    #[serde(default)]
    pub(crate) layout_turn: f64,
    pub(crate) right_angles: bool,
    /// Turned about all three axes.
    pub(crate) any_way: bool,
    /// Every other one stands on its head.
    pub(crate) flips: bool,
    /// From upright, 0, to square on the ground, 1.
    pub(crate) lean: f64,
    /// Turned to look down the slope.
    pub(crate) face_slope: f64,
    /// Leans to a random side by so much.
    pub(crate) tilt: [f64; 2],
    /// Follows the ground below it, not below its point.
    pub(crate) on_ground: bool,
    pub(crate) on_sea: bool,
    pub(crate) slope: [f64; 2],
    pub(crate) growth: [f64; 2],
    /// Smaller where it is warm (above 0) or dry (below 0).
    pub(crate) climate_bias: f64,
}

impl ObjectRecipe {
    /// Whether it is among the things of a level and above.
    pub(crate) fn shows(&self, min_level: u8) -> bool {
        self.level >= min_level
    }
}

impl Placement {
    /// Whether it stands on ground of a slope, 1 minus the cosine of the tilt.
    pub(crate) fn on_slope(&self, slope: f64) -> bool {
        let [least, most] = self.slope;
        // The client does not look at the slope for the widest ranges.
        if least <= 0.01 && most >= 0.33 {
            return true;
        }
        slope <= 2.0 * most && (least < 0.01 || slope >= least)
    }
}

/// Every object preset, by the GUID in its file. It joins the two ways the
/// game names one: a body by GUID, the ore areas of a `HarvestableProviderPreset`
/// by path.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ObjectPresets {
    by_guid: HashMap<Guid, ObjectPreset>,
    /// By their number.
    #[serde(default)]
    layouts: Vec<Vec<[f64; 3]>>,
}

#[derive(Deserialize)]
struct File {
    #[serde(rename = "GUID")]
    guid: Guid,
    #[serde(rename = "ObjectPresetGroups", default)]
    groups: Vec<Group>,
}

#[derive(Deserialize)]
struct Group {
    name: String,
    probability: f64,
    #[serde(rename = "Advanced Properties")]
    advanced: Advanced,
    #[serde(rename = "BrushProperties", default)]
    brushes: Vec<Brush>,
    #[serde(rename = "Procedural Distribution")]
    distribution: Distribution,
}

#[derive(Deserialize)]
struct Distribution {
    #[serde(rename = "GroundCoverProperties", default)]
    ground_cover: Vec<SmallThing>,
}

#[derive(Deserialize)]
#[expect(non_snake_case, reason = "the game's own names")]
struct SmallThing {
    sPath: String,
    sMaterialOverride: String,
    nInstances: u32,
    nViewDistanceRatio: u8,
    fMinScale: f64,
    fMaxScale: f64,
    fPlaneMaxDistError: f64,
    fZOffset: f64,
    fXYOffset: f64,
    bAlignToSurface: bool,
}

#[derive(Deserialize)]
#[expect(non_snake_case, reason = "the game's own names")]
struct Advanced {
    fMinElevation: f64,
    fMaxElevation: f64,
    fMinSpawnMask: f64,
    fMaxSpawnMask: f64,
    iOffsetArray: i64,
    iOffsetArraySwapLevel: i64,
    fBedrockOffset: f64,
    bBedrockOnly: bool,
    fGroundCoverMinSlope: f64,
    fGroundCoverMaxSlope: f64,
    bSpawnOceanLevel: bool,
}

#[derive(Deserialize)]
#[expect(non_snake_case, reason = "the game's own names")]
struct Brush {
    sPath: String,
    sMaterialOverride: String,
    nNumInstances: u32,
    nMipLevel: u8,
    nLodRatio: u8,
    fMinScale: f64,
    fMaxScale: f64,
    fHumidScaleBias: f64,
    fRandomOffsetMin: f64,
    fRandomOffsetMax: f64,
    fRandomZOffsetMin: f64,
    fRandomZOffsetMax: f64,
    fRandomRotationRange: f64,
    fLODClusterRandomRotationRange: f64,
    bOaCluster: bool,
    b90DegreesRandomRotation: bool,
    bRandomRotationOnAllAxis: bool,
    bRandom180Flip: bool,
    fAlignToNormalCoefficient: f64,
    fAlignToSlopeCoefficient: f64,
    fRandomZDirNoiseMin: f64,
    fRandomZDirNoiseMax: f64,
    bRecomputeElevationOnOffset: bool,
    bSnapToOceanSurface: bool,
    fMinSlope: f64,
    fMaxSlope: f64,
    fMinSpawnMask: f64,
    fMaxSpawnMask: f64,
}

impl From<Group> for ObjectGroup {
    fn from(group: Group) -> Self {
        let advanced = group.advanced;
        Self {
            name: group.name,
            chance: group.probability,
            heights: [advanced.fMinElevation, advanced.fMaxElevation],
            growth: [advanced.fMinSpawnMask, advanced.fMaxSpawnMask],
            on_rock: advanced.bBedrockOnly,
            rock_offset: advanced.fBedrockOffset,
            layout: u32::try_from(advanced.iOffsetArray).ok(),
            swap_level: u8::try_from(advanced.iOffsetArraySwapLevel).ok(),
            objects: group.brushes.into_iter().map(ObjectRecipe::from).collect(),
            ground_cover: (group.distribution.ground_cover.into_iter())
                .map(GroundCoverRecipe::from)
                .collect(),
            cover_slope: [advanced.fGroundCoverMinSlope, advanced.fGroundCoverMaxSlope],
            cover_on_sea: advanced.bSpawnOceanLevel,
        }
    }
}

impl From<SmallThing> for GroundCoverRecipe {
    fn from(thing: SmallThing) -> Self {
        Self {
            model: thing.sPath,
            material: Some(thing.sMaterialOverride).filter(|m| !m.is_empty()),
            count: thing.nInstances,
            view_distance: thing.nViewDistanceRatio,
            scale: [thing.fMinScale, thing.fMaxScale],
            unevenness: thing.fPlaneMaxDistError,
            raise: thing.fZOffset,
            offset: thing.fXYOffset,
            leans: thing.bAlignToSurface,
        }
    }
}

impl From<Brush> for ObjectRecipe {
    fn from(brush: Brush) -> Self {
        Self {
            model: brush.sPath,
            material: Some(brush.sMaterialOverride).filter(|m| !m.is_empty()),
            count: brush.nNumInstances,
            level: brush.nMipLevel,
            lod_ratio: brush.nLodRatio,
            scale: [brush.fMinScale, brush.fMaxScale],
            cluster: brush.bOaCluster,
            placement: Placement {
                offset: [brush.fRandomOffsetMin, brush.fRandomOffsetMax],
                raise: [brush.fRandomZOffsetMin, brush.fRandomZOffsetMax],
                turn: brush.fRandomRotationRange,
                layout_turn: brush.fLODClusterRandomRotationRange,
                right_angles: brush.b90DegreesRandomRotation,
                any_way: brush.bRandomRotationOnAllAxis,
                flips: brush.bRandom180Flip,
                lean: brush.fAlignToNormalCoefficient,
                face_slope: brush.fAlignToSlopeCoefficient,
                tilt: [brush.fRandomZDirNoiseMin, brush.fRandomZDirNoiseMax],
                on_ground: brush.bRecomputeElevationOnOffset,
                on_sea: brush.bSnapToOceanSurface,
                slope: [brush.fMinSlope, brush.fMaxSlope],
                growth: [brush.fMinSpawnMask, brush.fMaxSpawnMask],
                climate_bias: brush.fHumidScaleBias,
            },
        }
    }
}

impl ObjectPresets {
    pub fn new() -> Self {
        Self::default()
    }

    /// Read every `.opr` file. Empty for a snapshot-backed [`AssetSource`].
    pub fn build(assets: &AssetSource) -> Result<Self> {
        let is_opr = |path: &str| {
            path.rsplit_once('.')
                .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("opr"))
        };
        let mut out = Self::new();
        for entry in assets.find(is_opr) {
            let bytes = assets.read_entry(&entry)?;
            let json = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
            let file: File = serde_json::from_slice(json)
                .map_err(|e| Error::Planet(format!("{}: {e}", entry.name)))?;
            out.insert(ObjectPreset {
                guid: file.guid,
                path: record_path(entry.name),
                groups: file.groups.into_iter().map(ObjectGroup::from).collect(),
            });
        }
        out.layouts = layouts(assets)?;
        info!(
            object_presets = out.len(),
            layouts = out.layouts.len(),
            "built object presets"
        );
        Ok(out)
    }

    /// Where the things of a group with a fixed layout stand, from their point:
    /// the first thing at the first place and so on, and from the start again.
    /// X, Y and up, m. `None` when there is no layout of that number.
    pub fn layout(&self, number: u32) -> Option<&[[f64; 3]]> {
        let layout = self.layouts.get(number as usize)?;
        (!layout.is_empty()).then_some(layout)
    }

    /// Only the presets of these GUIDs, with all layouts.
    pub fn only<'a>(&self, guids: impl IntoIterator<Item = &'a Guid>) -> Self {
        let found = guids.into_iter().filter_map(|guid| self.by_guid.get(guid));
        Self {
            by_guid: found.map(|p| (p.guid, p.clone())).collect(),
            layouts: self.layouts.clone(),
        }
    }

    /// Insert or replace a preset.
    pub fn insert(&mut self, preset: ObjectPreset) {
        self.by_guid.insert(preset.guid, preset);
    }
}

/// The places in the layouts' models, as the client reads them: files and nodes
/// are counted from 0, and the first missing one ends the list.
fn layouts(assets: &AssetSource) -> Result<Vec<Vec<[f64; 3]>>> {
    let mut out = Vec::new();
    for number in 0..MOST {
        let path = format!("{LAYOUTS}{number:02}.cgf");
        let Some(bytes) = assets.try_read(&path)? else {
            break;
        };
        let nodes = Mesh::parse(&bytes, None)?.nodes;
        out.push(places(&nodes));
    }
    Ok(out)
}

fn places(nodes: &[MeshNode]) -> Vec<[f64; 3]> {
    let transforms = node_transforms(nodes);
    let place = |number| {
        let name = format!("helper_{number:02}");
        let at = (nodes.iter()).position(|n| n.name.eq_ignore_ascii_case(&name))?;
        Some(transforms[at].map(|row| f64::from(row[3])))
    };
    (0..MOST).map_while(place).collect()
}

fn record_path(path: &str) -> String {
    let path = path.replace('\\', "/").to_ascii_lowercase();
    path.strip_prefix("data/")
        .map_or(path.clone(), str::to_string)
}

impl RecordCollection for ObjectPresets {
    type Item = ObjectPreset;

    fn get(&self, guid: &Guid) -> Option<&ObjectPreset> {
        self.by_guid.get(guid)
    }

    fn len(&self) -> usize {
        self.by_guid.len()
    }

    fn iter(&self) -> impl Iterator<Item = (&Guid, &ObjectPreset)> + '_ {
        self.by_guid.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::{MeshNode, places, record_path};

    #[test]
    fn paths_are_spelled_as_in_records() {
        let archive = "Data\\Libs\\ObjectPresets\\PU\\trash_dump_01.opr";
        assert_eq!(
            record_path(archive),
            "libs/objectpresets/pu/trash_dump_01.opr"
        );
    }

    /// Counted from 0 up to the first that is missing, in whichever order the
    /// file has them.
    #[test]
    fn places_of_a_layout_are_its_helpers() {
        let node = |name: &str, x: f32| MeshNode {
            name: name.into(),
            parent: None,
            properties: String::new(),
            volume: 0.0,
            transform: [
                [1.0, 0.0, 0.0, x],
                [0.0, 1.0, 0.0, 2.0],
                [0.0, 0.0, 1.0, 3.0],
            ],
        };
        let nodes = [
            ("helper_01", 5.0),
            ("other", 7.0),
            ("helper_00", 4.0),
            ("helper_03", 9.0),
        ];
        let nodes = nodes.map(|(name, x)| node(name, x));
        assert_eq!(places(&nodes), [[4.0, 2.0, 3.0], [5.0, 2.0, 3.0]]);
    }
}
