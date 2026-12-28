//! The planet document of an `.ale` file.

use sc_extract::object_container::{Socpak, chunks_of};
use sc_extract::{AssetSource, Error, Guid, Result};
use sc_locations::{Body, Transform};
use serde::Deserialize;

use crate::air::{RawAir, RawFog};
use crate::vector::Vector;

/// CrCh chunk type of the planet document.
const DOCUMENT: u16 = 0x0011;

#[derive(Deserialize)]
struct Document {
    data: Planet,
}

#[derive(Deserialize)]
pub(crate) struct Planet {
    #[serde(rename = "General")]
    pub(crate) general: General,
    #[serde(rename = "globalSplatXY")]
    pub(crate) cells: [usize; 2],
    /// Four bytes per cell.
    #[serde(rename = "splatMap")]
    pub(crate) splat_map: Vec<u8>,
    #[serde(rename = "randomOffsetXY")]
    pub(crate) shift_cells: [usize; 2],
    /// One byte per shift cell; the rest is not read.
    #[serde(rename = "randomOffset")]
    pub(crate) shifts: Vec<u8>,
    /// Index into `General::brushes`, by temperature and humidity.
    #[serde(rename = "brushIDLUT")]
    pub(crate) brush_table: Vec<Vec<u8>>,
    /// Index into `General::object_presets`, likewise.
    #[serde(rename = "objectPresetLUT")]
    pub(crate) object_table: Vec<Vec<u8>>,
    /// Index into `TextureLayers::ground` in the low five bits, likewise.
    #[serde(rename = "groundTexIDLUT", default)]
    pub(crate) layer_table: Vec<Vec<u8>>,
    /// Colour and gloss of the ground, likewise.
    #[serde(rename = "nearColorGlossLUT", default)]
    pub(crate) soil_colors: ColorTable,
    /// The same of bare rock.
    #[serde(rename = "bedrockColorGlossLUT", default)]
    pub(crate) rock_colors: ColorTable,
    #[serde(rename = "oceanParams", default)]
    pub(crate) ocean: Ocean,
    #[serde(rename = "atmoParams")]
    pub(crate) air: Option<RawAir>,
    #[serde(rename = "groundFogParams")]
    pub(crate) fog: Option<RawFog>,
    #[serde(default)]
    pub(crate) areas: Vec<Area>,
    #[serde(rename = "geometryModifiers", default)]
    pub(crate) levelings: Vec<Modifier>,
}

/// Ground kept clear, or a hole in it.
#[derive(Deserialize)]
pub(crate) struct Area {
    #[serde(rename = "type")]
    pub(crate) kind: String,
    /// The columns are as long as the box reaches from its middle.
    #[serde(rename = "planetRelativeTM")]
    pub(crate) at: Transform,
}

/// A change to the ground; four in microTech's document are of kinds that
/// are not read.
#[derive(Deserialize)]
pub(crate) struct Modifier {
    #[serde(rename = "noisySmoothingArea")]
    pub(crate) noisy: Option<NoisyLeveling>,
}

#[derive(Deserialize)]
pub(crate) struct NoisyLeveling {
    #[serde(rename = "transform")]
    pub(crate) center: Vector,
    #[serde(rename = "upDir")]
    pub(crate) up: Vector,
    #[serde(rename = "obb")]
    pub(crate) shape: Extent,
    #[serde(rename = "sortOrder")]
    pub(crate) order: i64,
    #[serde(rename = "rollOff")]
    pub(crate) fade: f64,
    pub(crate) strength: f64,
    #[serde(rename = "Noise")]
    pub(crate) noise: f64,
    #[serde(rename = "NoiseFreq")]
    pub(crate) frequency: f64,
    #[serde(rename = "NoiseSeed")]
    pub(crate) seed: f64,
}

#[derive(Deserialize)]
pub(crate) struct Extent {
    #[serde(rename = "h")]
    pub(crate) half: Vector,
}

/// A table in several sizes, of which the client reads the second.
#[derive(Default, Deserialize)]
pub(crate) struct ColorTable {
    #[serde(default)]
    pub(crate) mip1: Vec<Vec<[u8; 4]>>,
}

#[derive(Default, Deserialize)]
pub(crate) struct Ocean {
    #[serde(rename = "General", default)]
    pub(crate) general: OceanGeneral,
    #[serde(rename = "Geometry", default)]
    pub(crate) geometry: OceanGeometry,
}

#[derive(Default, Deserialize)]
pub(crate) struct OceanGeneral {
    #[serde(rename = "Enabled", default)]
    pub(crate) enabled: bool,
    #[serde(rename = "Frozen", default)]
    pub(crate) frozen: bool,
}

#[derive(Default, Deserialize)]
pub(crate) struct OceanGeometry {
    /// Over the planet's radius, m, in spite of its name.
    #[serde(rename = "OceanRadius", default)]
    pub(crate) height: f64,
}

#[derive(Deserialize)]
pub(crate) struct General {
    #[serde(rename = "tSphere")]
    pub(crate) sphere: Sphere,
    #[serde(rename = "uniqueEcoSystemsGUIDs")]
    pub(crate) ecosystems: Vec<Guid>,
    #[serde(rename = "uniqueObjectPresetsGUIDs")]
    pub(crate) object_presets: Vec<Guid>,
    pub(crate) brushes: Vec<Brush>,
    #[serde(rename = "textureLayers")]
    pub(crate) layers: TextureLayers,
    /// What grows by the sea as well, unless the brush has its own.
    #[serde(rename = "coastDressing", default)]
    pub(crate) coast: Dressing,
    /// It grows between the second and the third of these heights over the
    /// radius, m. Between the first two its ground cover grows in place of the
    /// ground's own; its large things the 5.0 client works out there and then
    /// does not use.
    #[serde(rename = "coastOPRElevationMin", default)]
    pub(crate) coast_least: f64,
    #[serde(rename = "coastOPRElevationMax", default)]
    pub(crate) coast_from: f64,
    #[serde(rename = "coastOPRElevationBlendMax", default)]
    pub(crate) coast_to: f64,
    /// The planet format: `eV4`, or `eV5` on Nyx I.
    #[serde(rename = "bV5Planet")]
    pub(crate) format: String,
}

#[derive(Deserialize)]
pub(crate) struct Brush {
    pub(crate) name: String,
    #[serde(rename = "surfaceBrush", default)]
    pub(crate) surface: SurfaceBrush,
}

#[derive(Default, Deserialize)]
pub(crate) struct SurfaceBrush {
    #[serde(rename = "blendedObjectPresets", default)]
    pub(crate) presets: Vec<PresetChoice>,
    #[serde(rename = "coastDressing", default)]
    pub(crate) coast: Dressing,
}

/// An object preset that adds to the one of the ground.
#[derive(Default, Deserialize)]
pub(crate) struct Dressing {
    /// Empty for none.
    #[serde(default)]
    pub(crate) guid: Guid,
}

/// Object presets of which one is picked at each point.
#[derive(Default, Deserialize)]
pub(crate) struct PresetChoice {
    #[serde(rename = "weightedObjectPresets", default)]
    pub(crate) presets: Vec<WeightedPreset>,
}

#[derive(Deserialize)]
pub(crate) struct WeightedPreset {
    /// Into `General::object_presets`; negative for none.
    #[serde(rename = "objectPresetIndex")]
    pub(crate) index: i64,
    #[serde(rename = "probability")]
    pub(crate) weight: u32,
}

#[derive(Deserialize)]
pub(crate) struct TextureLayers {
    #[serde(rename = "groundLayers", default)]
    pub(crate) ground: Vec<LayerTexture>,
    /// Coarser ones, one for every two of the others.
    #[serde(rename = "mediumLayers", default)]
    pub(crate) relief: Vec<LayerTexture>,
    /// How far an ecosystem's own climate moves the body's, 255 for fully.
    #[serde(rename = "localHumidityInfluence")]
    pub(crate) humidity: f64,
    #[serde(rename = "localTemperatureInfluence")]
    pub(crate) temperature: f64,
}

#[derive(Deserialize)]
pub(crate) struct LayerTexture {
    /// Within the folder of its kind.
    #[serde(rename = "textureName")]
    pub(crate) file: String,
    #[serde(rename = "surfaceTypeName", default)]
    pub(crate) surface: String,
}

#[derive(Deserialize)]
pub(crate) struct Sphere {
    #[serde(rename = "sMaterialTerrainPlanet")]
    pub(crate) material: String,
    #[serde(rename = "fPlanetTerrainRadius")]
    pub(crate) radius: f64,
    /// Metres from the lowest to the highest value of the global map.
    #[serde(rename = "fScaleH")]
    pub(crate) scale: f64,
    /// The global map's value at the radius.
    #[serde(rename = "fNegativeOffsetWorld")]
    pub(crate) zero: f64,
    /// Cells one ecosystem tile covers.
    #[serde(rename = "fFractalScale")]
    pub(crate) cells_per_tile: f64,
    /// Strength of the ecosystems' relief, km.
    #[serde(rename = "fGScale")]
    pub(crate) relief: f64,
    /// Tiles shift along both axes on their own, not together.
    #[serde(rename = "bRandomOffsetsIn2D")]
    pub(crate) shifts_2d: bool,
    /// How often the client halves the sides of the cube around the body for
    /// its ground cover, less 9.
    #[serde(rename = "iTessDepth", default)]
    pub(crate) depth: i32,
    /// How steep the ground is where bare rock begins, as 1 minus the cosine.
    #[serde(rename = "fBedrockSlopeCutoff", default)]
    pub(crate) rock_slope: f64,
    #[serde(rename = "bHemisphereMapping")]
    pub(crate) hemispheres: bool,
    #[serde(rename = "bGasGiant")]
    pub(crate) gas_giant: bool,
}

impl Planet {
    /// The document of `body`; `None` when its container holds none.
    pub(crate) fn read(assets: &AssetSource, body: &Body) -> Result<Option<Self>> {
        let mut pak = Socpak::open(assets.read_data(&body.container)?)?;
        let ale = (0..pak.len()).find(|&i| {
            pak.name(i)
                .is_some_and(|n| n.to_ascii_lowercase().ends_with(".ale"))
        });
        let Some(ale) = ale else {
            return Ok(None);
        };
        let ale = pak.read(ale)?;
        let Some(json) = chunks_of(&ale, DOCUMENT)?.into_iter().next() else {
            return Ok(None);
        };
        let bad = |why: String| Error::Planet(format!("{}: {why}", body.container));
        let planet = serde_json::from_slice::<Document>(json.strip_suffix(b"\0").unwrap_or(json))
            .map_err(|e| bad(e.to_string()))?
            .data;
        let area = |[w, h]: [usize; 2]| w * h;
        if area(planet.cells) == 0
            || area(planet.shift_cells) == 0
            || planet.splat_map.len() < area(planet.cells) * 4
            || planet.shifts.len() < area(planet.shift_cells)
        {
            return Err(bad("its grids are shorter than their size".into()));
        }
        Ok(Some(planet))
    }
}
