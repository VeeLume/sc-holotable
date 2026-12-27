//! The planet document of an `.ale` file.

use sc_extract::object_container::{Socpak, chunks_of};
use sc_extract::{AssetSource, Error, Guid, Result};
use sc_locations::Body;
use serde::Deserialize;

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
    /// Colour and gloss of the ground, likewise.
    #[serde(rename = "nearColorGlossLUT", default)]
    pub(crate) soil_colors: ColorTable,
    /// The same of bare rock.
    #[serde(rename = "bedrockColorGlossLUT", default)]
    pub(crate) rock_colors: ColorTable,
    #[serde(rename = "oceanParams", default)]
    pub(crate) ocean: Ocean,
}

/// The largest of a table's sizes; the smaller ones are not read.
#[derive(Default, Deserialize)]
pub(crate) struct ColorTable {
    #[serde(default)]
    pub(crate) mip0: Vec<Vec<[u8; 4]>>,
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
    pub(crate) influence: Influence,
    /// The planet format: `eV4`, or `eV5` on Nyx I.
    #[serde(rename = "bV5Planet")]
    pub(crate) format: String,
}

#[derive(Deserialize)]
pub(crate) struct Brush {
    pub(crate) name: String,
}

/// How far an ecosystem's own climate moves the body's, 255 for fully.
#[derive(Deserialize)]
pub(crate) struct Influence {
    #[serde(rename = "localHumidityInfluence")]
    pub(crate) humidity: f64,
    #[serde(rename = "localTemperatureInfluence")]
    pub(crate) temperature: f64,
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
