//! Coordination build-context + bundled processed snapshot.
//!
//! [`build_foundations`] runs every foundational cooked index in **one**
//! `db.all_records()` pass via the bundled-walk API, instead of four separate
//! `X::build` calls. [`HolotableSnapshot`] is the serializable bundle of those
//! indices for fast load (it rides in a [`sc_extract::ProcessedSnapshot`]).

use std::path::Path;

use sc_extract::{
    BundledWalk, Datacore, ProcessedSnapshot, RecordPaths, RecordPathsBuilder, Result, SnapshotMeta,
};
use sc_gathering::Providers;
use sc_items::{Items, ItemsBuilder};
use sc_law::{Jurisdictions, JurisdictionsBuilder};
use sc_locations::{Amenities, AmenitiesBuilder, Locations, LocationsBuilder};
use sc_manufacturers::{Manufacturers, ManufacturersBuilder};
use sc_resources::{Resources, ResourcesBuilder};
use sc_tags::{Tags, TagsBuilder};
use serde::{Deserialize, Serialize};

/// Every foundational cooked index, built together. See
/// [`HolotableSnapshot`] for the persistable form.
pub struct Foundations {
    pub items: Items,
    pub tags: Tags,
    pub manufacturers: Manufacturers,
    pub resources: Resources,
    pub jurisdictions: Jurisdictions,
    pub locations: Locations,
    /// What a [`sc_locations::Location::amenities`] entry is.
    pub amenities: Amenities,
    pub paths: RecordPaths,
    /// Resource-gathering providers (mining/salvage/plants spine). Built after
    /// the bundled walk because it needs `paths` (to classify gathering mode
    /// from the rock's `MiningGlobalParams` record name).
    pub gathering: Providers,
}

/// Build all foundational indices in a single bundled `all_records` pass.
///
/// The `RecordPaths` member declares [`sc_extract::Interest::AllRecords`], so
/// the walk is a full pass and the four type-readers ride along for free —
/// strictly cheaper than five independent `X::build`s.
pub fn build_foundations(datacore: &Datacore) -> Foundations {
    let (items, tags, manufacturers, resources, jurisdictions, locations, amenities, paths) =
        BundledWalk::new(datacore).run((
            ItemsBuilder::default(),
            TagsBuilder::default(),
            ManufacturersBuilder::default(),
            ResourcesBuilder::default(),
            JurisdictionsBuilder::default(),
            LocationsBuilder::default(),
            AmenitiesBuilder::default(),
            RecordPathsBuilder::default(),
        ));
    // gathering needs `paths` (mode classification), so it's a cheap post-walk
    // build over the ~49 provider presets rather than a bundled visitor.
    let gathering = Providers::build(datacore.records(), &paths);
    Foundations {
        items,
        tags,
        manufacturers,
        resources,
        jurisdictions,
        locations,
        amenities,
        paths,
        gathering,
    }
}

/// Cook-format version of [`HolotableSnapshot`]. Bump when any included
/// index's serialized layout changes.
///
/// v2 (2026-05-31): added optional `resources: Resources` field.
/// v3 (2026-06-03): added optional `locations: Locations` field.
/// v4 (2026-06-18): added optional `gathering: Providers` field.
/// v5 (2026-10-21): `Item` gained `tags`, `required_tags` and `mass` (in
/// v0.27.0; `#[serde(default)]` would let a v4 snapshot load with them empty).
/// v6 (2026-10-21): `Item` gained `inventory`.
/// v7 (2026-10-21): `Location` gained `quantum`.
/// v8 (2026-11-15): `Locations` persists the `SSolarSystem` links behind
/// `system_of` (a v7 snapshot would load without them).
/// v9 (2026-11-16): added optional `jurisdictions: Jurisdictions` field.
/// v10 (2026-11-17): `Resource::groups` and `Item::resource_container` (a v9
/// snapshot would load with them empty).
/// v11 (2026-12-03): `Manufacturers` indexes every record per code (a v10
/// snapshot holds one GUID per code and would not load).
/// v12 (2026-12-27): added optional `amenities: Amenities` field, and
/// `Location::amenities` (a v11 snapshot would load with it empty).
/// v13 (2026-12-27): `Provider::areas` and `GatherableElement::entity_class`
/// (a v12 snapshot would not load), and `Location::star_map_material`.
pub const HOLOTABLE_COOK_VERSION: u32 = 13;

/// A batteries-included bundle of cooked indices, serializable for fast load.
///
/// Fields are optional so a producer can ship only what a consumer needs and a
/// consumer can tolerate a producer that omitted some. Persisted via
/// [`sc_extract::ProcessedSnapshot`]. `Items` serializes its generated
/// enums as DCB strings (see `sc_items`' serde adapter).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HolotableSnapshot {
    pub items: Option<Items>,
    pub tags: Option<Tags>,
    pub manufacturers: Option<Manufacturers>,
    pub resources: Option<Resources>,
    pub jurisdictions: Option<Jurisdictions>,
    pub locations: Option<Locations>,
    pub amenities: Option<Amenities>,
    pub paths: Option<RecordPaths>,
    pub gathering: Option<Providers>,
}

impl HolotableSnapshot {
    /// Capture the serde-clean indices from a live [`Foundations`].
    pub fn from_foundations(f: &Foundations) -> Self {
        Self {
            items: Some(f.items.clone()),
            tags: Some(f.tags.clone()),
            manufacturers: Some(f.manufacturers.clone()),
            resources: Some(f.resources.clone()),
            jurisdictions: Some(f.jurisdictions.clone()),
            locations: Some(f.locations.clone()),
            amenities: Some(f.amenities.clone()),
            paths: Some(f.paths.clone()),
            gathering: Some(f.gathering.clone()),
        }
    }

    /// Serialize and write to `path` (zstd + msgpack, version-guarded).
    pub fn save(&self, meta: SnapshotMeta, path: &Path) -> Result<()> {
        ProcessedSnapshot::new(meta, HOLOTABLE_COOK_VERSION, self.clone()).save(path)
    }

    /// Load from `path`, rejecting a stale cook version (caller falls back to a
    /// raw hydrate or a fresh [`build_foundations`]).
    pub fn load(path: &Path) -> Result<Self> {
        Ok(
            ProcessedSnapshot::<HolotableSnapshot>::load(path, HOLOTABLE_COOK_VERSION)?
                .into_index(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_extract::{Guid, RecordPath};

    #[test]
    fn holotable_snapshot_round_trip() {
        let mut paths = RecordPaths::new();
        paths.insert(RecordPath {
            guid: Guid::from_bytes([1; 16]),
            name: "X".into(),
            struct_index: 0,
            is_main: true,
            path: "libs/foundry/records/a/b.xml".into(),
        });
        let snap = HolotableSnapshot {
            tags: Some(Tags::new()),
            manufacturers: Some(Manufacturers::new()),
            resources: Some(Resources::new()),
            jurisdictions: Some(Jurisdictions::new()),
            paths: Some(paths),
            ..Default::default()
        };

        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("holotable.cook");
        snap.save(SnapshotMeta::default(), &p).unwrap();

        let loaded = HolotableSnapshot::load(&p).unwrap();
        assert_eq!(loaded.paths.expect("paths present").len(), 1);
        assert!(loaded.tags.is_some());
        assert!(loaded.manufacturers.is_some());
        assert!(loaded.resources.is_some());
        assert!(loaded.jurisdictions.is_some());
    }
}
