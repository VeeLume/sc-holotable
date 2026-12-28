//! `libs/ecosystems/**.eco`: the repeating ground patterns bodies are made of.

use std::collections::HashMap;

use sc_extract::{AssetSource, Error, Guid, RecordCollection, Result};
use serde::{Deserialize, Serialize};
use tracing::{debug, info};

/// One ecosystem: a square of ground that repeats wherever a body uses it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ecosystem {
    /// The file's own GUID, which bodies name it by. Not a DataCore record.
    pub guid: Guid,
    /// Its relief map, as an archive path.
    pub elevation: String,
    /// Its humidity and temperature map, as an archive path.
    pub climate: String,
    /// Its map of where rocks and plants stand denser, as an archive path.
    /// Two ecosystems name one the archive does not have.
    #[serde(default)]
    pub growth: String,
    /// The lowest its relief goes, m, as the file beside its maps says. 0
    /// where the archive has no such file.
    #[serde(default)]
    pub lowest: f64,
}

/// Every ecosystem, by the GUID in its file.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Ecosystems {
    by_guid: HashMap<Guid, Ecosystem>,
}

#[derive(Deserialize)]
struct File {
    #[serde(rename = "GUID")]
    guid: Guid,
    #[serde(rename = "Textures")]
    textures: Textures,
}

#[derive(Deserialize)]
struct Textures {
    #[serde(rename = "elevationTexture")]
    elevation: String,
    #[serde(rename = "ecoSystemClimateTexture")]
    climate: String,
    #[serde(rename = "ObjectPresetSpawnMask", default)]
    growth: String,
    #[serde(rename = "ecoSystemDataTexture", default)]
    data: String,
}

/// The `.json` beside an ecosystem's data texture.
#[derive(Deserialize)]
struct Relief {
    min_elevation: f64,
}

impl Ecosystems {
    pub fn new() -> Self {
        Self::default()
    }

    /// Read every `.eco` file. Empty for a snapshot-backed [`AssetSource`].
    pub fn build(assets: &AssetSource) -> Result<Self> {
        let is_eco = |path: &str| {
            path.rsplit_once('.')
                .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("eco"))
        };
        let mut out = Self::new();
        let bad = |path: &str, e| Error::Planet(format!("{path}: {e}"));
        for entry in assets.find(is_eco) {
            let file: File = serde_json::from_slice(&assets.read_entry(&entry)?)
                .map_err(|e| bad(entry.name, e))?;
            let path = |name: String| format!("textures/planets/terrain/{name}");
            let data = path(file.textures.data);
            let relief = format!("{}.json", data.trim_end_matches(".tif"));
            let lowest = match assets.read_data(&relief) {
                Err(Error::FileNotInP4k(_)) => {
                    debug!(ecosystem = entry.name, "no lowest relief");
                    0.0
                }
                raw => {
                    serde_json::from_slice::<Relief>(&raw?)
                        .map_err(|e| bad(&relief, e))?
                        .min_elevation
                }
            };
            out.insert(Ecosystem {
                guid: file.guid,
                elevation: path(file.textures.elevation),
                climate: path(file.textures.climate),
                growth: path(file.textures.growth),
                lowest,
            });
        }
        info!(ecosystems = out.len(), "built ecosystems");
        Ok(out)
    }

    /// Insert or replace an ecosystem.
    pub fn insert(&mut self, ecosystem: Ecosystem) {
        self.by_guid.insert(ecosystem.guid, ecosystem);
    }
}

impl RecordCollection for Ecosystems {
    type Item = Ecosystem;

    fn get(&self, guid: &Guid) -> Option<&Ecosystem> {
        self.by_guid.get(guid)
    }

    fn len(&self) -> usize {
        self.by_guid.len()
    }

    fn iter(&self) -> impl Iterator<Item = (&Guid, &Ecosystem)> + '_ {
        self.by_guid.iter()
    }
}
