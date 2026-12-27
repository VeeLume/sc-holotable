//! `libs/objectpresets/**.opr`: what grows and lies on a kind of ground.

use std::collections::HashMap;

use sc_extract::{AssetSource, Error, Guid, RecordCollection, Result};
use serde::{Deserialize, Serialize};
use tracing::info;

/// One object preset file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectPreset {
    /// The file's own GUID, which [`GroundType::objects`](crate::GroundType)
    /// names it by. Not a DataCore record.
    pub guid: Guid,
    /// Its archive path without `Data`, lower-case, with forward slashes:
    /// how records name it.
    pub path: String,
}

/// Every object preset, by the GUID in its file. It joins the two ways the
/// game names one: a body by GUID, the ore areas of a `HarvestableProviderPreset`
/// by path.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ObjectPresets {
    by_guid: HashMap<Guid, ObjectPreset>,
}

#[derive(Deserialize)]
struct File {
    #[serde(rename = "GUID")]
    guid: Guid,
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
            });
        }
        info!(object_presets = out.len(), "built object presets");
        Ok(out)
    }

    /// Insert or replace a preset.
    pub fn insert(&mut self, preset: ObjectPreset) {
        self.by_guid.insert(preset.guid, preset);
    }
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
    use super::record_path;

    #[test]
    fn paths_are_spelled_as_in_records() {
        let archive = "Data\\Libs\\ObjectPresets\\PU\\trash_dump_01.opr";
        assert_eq!(
            record_path(archive),
            "libs/objectpresets/pu/trash_dump_01.opr"
        );
    }
}
