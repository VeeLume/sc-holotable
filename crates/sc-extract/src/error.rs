//! Error type for the `sc-extract` crate.
//!
//! One unified [`Error`] enum covers every failure path in sc-extract.
//! Variants are added as new modules land; the enum is `#[non_exhaustive]`
//! so additions are non-breaking.

use std::io;
use std::path::PathBuf;

/// Convenience [`std::result::Result`] alias with [`Error`] as the error type.
pub type Result<T> = std::result::Result<T, Error>;

/// Errors returned by sc-extract operations.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    // ── Localization ─────────────────────────────────────────────────────
    /// A `global.ini` file could not be read from disk.
    #[error("failed to read locale file at {path}")]
    LocaleIoError {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    /// A `global.ini` byte buffer could not be decoded as UTF-16 LE.
    /// This happens when the file is corrupted or not actually a Star
    /// Citizen localization file (e.g. the caller passed a `.p4k` by mistake).
    #[error("locale bytes are not valid UTF-16 LE")]
    LocaleDecodeFailed,

    /// A line in `global.ini` was malformed (no `=` separator).
    #[error("malformed locale line at {line_number}: {line}")]
    LocaleMalformedLine { line_number: usize, line: String },

    // ── Asset / P4K access ───────────────────────────────────────────────
    /// Failed to open a `Data.p4k` archive.
    #[error("failed to open P4K archive at {path}")]
    P4kOpen {
        path: PathBuf,
        #[source]
        source: svarog_p4k::Error,
    },

    /// A lookup or read against an already-open P4K failed.
    #[error("P4K operation failed")]
    P4k(#[from] svarog_p4k::Error),

    /// The caller asked for a file path that doesn't exist in the P4K.
    #[error("file not found in P4K: {0}")]
    FileNotInP4k(String),

    // ── Object containers (socpak / .soc / CryXmlB) ──────────────────────
    /// A `.socpak` could not be opened or read as a ZIP archive.
    #[error("socpak archive error")]
    Socpak(#[source] zip::result::ZipError),

    /// Reading a member out of a `.socpak` failed.
    #[error("failed to read socpak member")]
    SocpakRead(#[source] io::Error),

    /// A CrCh `.soc`/`.pla` chunk container was malformed (truncated header,
    /// chunk range past EOF, …).
    #[error("malformed CrCh chunk container: {0}")]
    ChunkContainer(String),

    /// A CryXmlB payload (whole file or an embedded `.soc` chunk) failed to
    /// decode.
    #[error("CryXmlB decode failed: {0}")]
    CryXml(String),

    /// Decoded object-container XML could not be parsed into a node tree.
    #[error("object-container XML parse failed: {0}")]
    ObjectContainerXml(String),

    /// Object-container bytes were not a recognized form (not CrCh, not
    /// CryXmlB, and not UTF-8 XML).
    #[error("unrecognized object-container format: {0}")]
    ObjectContainerFormat(String),

    // ── UI fonts ─────────────────────────────────────────────────────────
    /// A `FontConfig.xml` was not a `<FontConfig>` document.
    #[error("malformed FontConfig.xml: {0}")]
    FontConfig(String),

    // ── Geometry ─────────────────────────────────────────────────────────
    /// An IVO geometry file (`.cgf` / `.cga` and its `m` companion) was
    /// malformed or lacked the chunk asked for.
    #[error("malformed IVO geometry: {0}")]
    Mesh(String),

    /// A `.mtl` material file was not a `<Material>` document.
    #[error("malformed material file: {0}")]
    Material(String),

    /// A `.cdf` character definition was not a `<CharacterDefinition>` document.
    #[error("malformed character definition: {0}")]
    Character(String),

    /// A `.chrparams` or Mannequin `.adb` was not the document it should be.
    #[error("malformed animation setup: {0}")]
    Mannequin(String),

    /// A vehicle XML was not a `<Vehicle>` document.
    #[error("malformed vehicle XML: {0}")]
    VehicleXml(String),

    /// A planet document (`.ale`), an ecosystem (`.eco`) or another file
    /// describing a body's surface was not what it should be.
    #[error("malformed planet file: {0}")]
    Planet(String),

    /// A DDS texture (or one of its split mip files) was malformed.
    #[error("malformed DDS texture: {0}")]
    Texture(String),

    // ── DCB parse ────────────────────────────────────────────────────────
    /// `Game2.dcb` could not be located inside the P4K archive.
    #[error("Game2.dcb not found inside P4K archive")]
    DcbNotFound,

    /// `Game2.dcb` bytes failed to parse as a DataCore database.
    #[error("failed to parse Game2.dcb")]
    DcbParse(#[source] svarog_datacore::Error),

    // ── Snapshot save / load ─────────────────────────────────────────────
    /// Reading a snapshot file from disk failed.
    #[error("failed to read snapshot at {path}")]
    SnapshotRead {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    /// Writing a snapshot file to disk failed.
    #[error("failed to write snapshot at {path}")]
    SnapshotWrite {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    /// Decoding snapshot bytes (msgpack) failed.
    #[error("failed to decode snapshot: {0}")]
    SnapshotDecode(String),

    /// Encoding a snapshot as msgpack failed.
    #[error("failed to encode snapshot: {0}")]
    SnapshotEncode(String),

    /// Zstd compression/decompression of a snapshot failed.
    #[error("snapshot compression error")]
    SnapshotCompression(#[source] io::Error),

    /// A loaded snapshot was written by an incompatible schema version.
    #[error("snapshot schema version mismatch: file has {found}, this build expects {expected}")]
    SnapshotVersionMismatch { expected: u32, found: u32 },

    /// A snapshot's captured-files map did not contain `game2.dcb` bytes,
    /// so [`crate::ExtractSnapshot::hydrate`] cannot rebuild the datacore.
    /// This happens when the snapshot was captured with
    /// `SnapshotCaptureConfig::archive_dcb = false` or was hand-constructed
    /// with the DCB omitted.
    #[error("snapshot does not contain game2.dcb bytes; cannot hydrate datacore")]
    SnapshotMissingDcb,

    /// A loaded [`crate::ProcessedSnapshot`]'s cooked-index format version did
    /// not match what this build expects. Distinct from
    /// [`Error::SnapshotVersionMismatch`] (the envelope) so a caller can tell
    /// "stale cooked index" apart from "unreadable envelope" — in both cases
    /// the right move is to fall back to a raw hydrate or fresh parse+rebuild.
    #[error(
        "processed snapshot cook schema mismatch: file has {found}, this build expects {expected}"
    )]
    ProcessedSnapshotStale { expected: u32, found: u32 },
}
