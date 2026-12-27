//! Shared game-data access for the sc-holotable workspace.
//!
//! `sc-extract` sits between raw svarog and the domain crates. It owns
//! the machinery that *every* domain needs, so each domain doesn't have
//! to re-derive it.
//!
//! # API shape
//!
//! The crate exposes three staged building blocks that map to the four
//! consumer patterns:
//!
//! ```no_run
//! // 1. install only — use sc-discovery, don't touch sc-extract
//! let install = sc_discovery::discover_primary()?;
//!
//! // 2. install + assets — open the archive, read files directly
//! let assets = sc_extract::AssetSource::from_install(&install)?;
//! let bytes = assets.read("data/some/file.xml")?;
//!
//! // 3. install + assets + datacore — full pipeline
//! let asset_data = sc_extract::AssetData::extract(
//!     &assets,
//!     &sc_extract::AssetConfig::standard(),
//! )?;
//! let datacore = sc_extract::Datacore::parse(&assets, &asset_data)?;
//! // Cooked indices are now explicit builders in their own crates, e.g.:
//! //   let items = sc_items::Items::build(datacore.records());
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! [`Datacore`] owns the live [`DataCoreDatabase`], so raw svarog queries
//! remain available via [`Datacore::db`] after high-level parsing.
//!
//! Persist a parse run with [`ExtractSnapshot`]: call
//! [`ExtractSnapshot::capture`] against a live [`AssetSource`] to archive
//! the raw `game2.dcb` + `global.ini` bytes under descriptive
//! [`SnapshotMeta`], then [`ExtractSnapshot::save`] to write the zstd-
//! compressed file. Load back with [`ExtractSnapshot::load`] (cheap, no
//! DCB parse) and [`ExtractSnapshot::hydrate`] (~15–25s re-parse) to
//! rebuild a live [`Datacore`] + [`AssetData`]. Historical snapshots are
//! forward/backward compatible across generator regenerations for the
//! same DCB, because the parse-time binding is deferred to load time.
//!
//! # svarog re-exports
//!
//! sc-extract publicly re-exports `svarog-common`, `svarog-datacore`, and
//! `svarog-p4k` in full as escape hatches, and cherry-picks the most
//! commonly used types at the crate root for ergonomic use:
//!
//! ```ignore
//! use sc_extract::{Guid, Value, Instance, DataCoreDatabase};
//! ```

mod animation;
mod asset_data;
mod asset_index;
mod assets;
mod bundled_walk;
mod character;
mod container_lights;
mod crc;
mod datacore;
mod error;
mod filters;
mod font_config;
mod graph;
mod locale;
mod mannequin;
mod material;
mod mesh;
mod navigation;
pub mod object_container;
mod physics;
mod pose;
mod processed_snapshot;
mod record_collection;
mod record_paths;
mod skeleton;
mod snapshot;
mod texture;
mod vehicle;

/// Machine-generated DataCore schema bindings — workspace-internal escape
/// hatch. Every type in this module mirrors a DCB struct or enum and
/// implements [`Extract`] for parsing from svarog `Instance` values.
pub use sc_extract_generated as generated;

pub use animation::{AnimationClip, AnimationClips, BoneChannel, Keyframe};
pub use asset_data::{AssetConfig, AssetData};
pub use asset_index::{AssetIndex, AssetIndexBuilder};
pub use assets::AssetSource;
pub use bundled_walk::{BundledWalk, Interest, RecordVisitor, VisitItem, VisitorSet};
pub use character::{AttachmentKind, CharacterAttachment, CharacterDefinition};
pub use container_lights::{ContainerLights, Lamp, LampState, Probe};
pub use crc::{CrcIndex, class_crc, crc32_ieee};
pub use datacore::Datacore;
pub use error::{Error, Result};
pub use filters::{is_playable_ship, is_playable_weapon};
pub use font_config::{FontConfig, FontMap};
pub use graph::ReferenceGraph;
pub use locale::{LocaleHashes, LocaleKey, LocaleMap, is_placeholder, strip_locale_metadata};
pub use mannequin::{AnimationDatabase, ChrClip, ChrParams, Fragment, FragmentClip, SubDatabase};
pub use material::{Material, MaterialLayer, MaterialTexture, SubMaterial};
pub use mesh::{BoneWeights, Mesh, MeshGeometry, MeshNode, Submesh, node_transforms, zone_hash};
pub use navigation::{NavigationMesh, NavigationTriangle};
pub use object_container::{IncludedObject, IncludedObjects, Socpak, XmlNode};
pub use physics::{PhysicsProxies, PhysicsProxy, ProxyKind, ProxyShape};
pub use pose::{BoneTransform, Pose};
pub use processed_snapshot::ProcessedSnapshot;
pub use record_collection::RecordCollection;
pub use record_paths::{RecordPath, RecordPaths, RecordPathsBuilder};
pub use sc_extract_generated::{
    Builder, DataPools, Extract, Handle, Pooled, RecordIndex, RecordLookup, RecordStore,
    UnknownRecordType,
};
pub use skeleton::{Bone, Skeleton};
pub use snapshot::{ExtractSnapshot, SnapshotCaptureConfig, SnapshotMeta};
pub use texture::{Texture, TextureFormat};
pub use vehicle::{
    ControlPriority, PortType, PriorityGroup, VehicleDefinition, VehiclePart, VehiclePort,
};

// ── svarog re-exports ──────────────────────────────────────────────────────

/// Access to the full `svarog-common` namespace (escape hatch).
pub use svarog_common;

/// Access to the full `svarog-datacore` namespace (escape hatch).
pub use svarog_datacore;

/// Access to the full `svarog-p4k` namespace (escape hatch). Most consumers
/// should go through [`AssetSource`] instead.
pub use svarog_p4k;

/// Star Citizen's custom 16-byte GUID type (re-exported from `svarog-common`).
pub use svarog_common::CigGuid as Guid;

/// Ergonomic top-level re-exports from `svarog-datacore`. Anything not in
/// this list is still reachable via `sc_extract::svarog_datacore::...`.
pub use svarog_datacore::{
    ArrayElementType, ArrayRef, DataCoreDatabase, DataType, Instance, InstanceRef, Query, Record,
    RecordRef, Value,
};

// ── Helpers ────────────────────────────────────────────────────────────────

/// Current UTC timestamp in RFC 3339 / ISO 8601 format for
/// [`SnapshotMeta::extracted_at`].
pub fn current_timestamp() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// Convenience: build a [`SnapshotMeta`] from a discovered installation and
/// the current time.
pub fn snapshot_meta_from_install(install: &sc_discovery::Installation) -> SnapshotMeta {
    SnapshotMeta {
        schema_version: ExtractSnapshot::SCHEMA_VERSION,
        game_version: install.short_version().to_string(),
        build_id: install.manifest.build_id.clone(),
        extracted_at: current_timestamp(),
    }
}
