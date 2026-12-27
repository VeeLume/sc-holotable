//! IVO geometry files (`.cgf` / `.cga`): the node tree and the volume each
//! node's mesh encloses ([`Mesh`]), or everything needed to draw it
//! ([`MeshGeometry`]).
//!
//! A geometry file holds the node tree (`NodeMeshCombo` chunk, `0x70697FDA`)
//! and names a companion (`x.cgf` → `x.cgfm`) whose `IvoSkin2` chunk
//! (`0xB8757777`) carries the triangles. Each submesh there names its node
//! (high 16 bits of its first word), so the volume a node's triangles enclose
//! follows from the divergence theorem. That is what breakable rocks need:
//! their `child_NN` nodes are the pieces they break into (see `sc-mining`).
//!
//! Layout (StarBreaker's reader, MIT, cross-checked on the mining meshes):
//! `IvoSkin2` = flags `u32`, mesh info (vertex / index / submesh counts at
//! +8 / +12 / +16, model bbox, scaling bbox at +48 / +60), submeshes from +168
//! at 48 bytes (first index, index count, page base at +4 / +8 / +16), then
//! tagged streams: positions (`0x91329AE9` / `0xB3A70D5E`; 16-byte quantised
//! `i16` over the scaling box, or 20-byte `f32`) and indices (`0xEECDC168`,
//! `u16` plus the submesh page base, or `u32`).
//!
//! Render streams ([`MeshGeometry`]): each vertex also carries a BGRA colour
//! and a half-float UV pair (bytes 8..16 of a quantised vertex, 12..20 of a
//! float one). `0x38A581FE` holds normals when 12 bytes wide (`f32 × 3`) and
//! the second UV pair (half floats) when 4 wide. Without those normals come
//! from `0x9CF3F615` (one `u32`, 15-15-1-1 packed unit vector), else from the
//! tangent frame: `0xB95E9A1B` is an SNorm `i16 × 4` quaternion (normal =
//! column 2, negated when `w < 0`), `0xEE057252` two packed unit vectors
//! (tangent, bitangent; bit 31 of the first is the bitangent sign). A
//! submesh's low 16 bits are its index into the `.mtl` submaterials; the
//! `MtlName` chunk (`0x83353333`, 128 bytes) names that `.mtl` without its
//! extension. Node transforms are the `BoneToWorld` 3 × 4 at node entry +80,
//! relative to the parent node.
//!
//! ```no_run
//! let install = sc_discovery::discover_primary()?;
//! let assets = sc_extract::AssetSource::from_install(&install)?;
//! let mesh = sc_extract::Mesh::read(&assets, "objects/gameplay/mining/asteroids/asteroid_01.cgf")?;
//! for node in &mesh.nodes {
//!     println!("{} {:.1} m3", node.name, node.volume);
//! }
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use crate::{AssetSource, Error, Result};

const IVO_MAGIC: &[u8; 4] = b"#ivo";
const NODE_MESH_COMBO: u32 = 0x7069_7FDA;
const IVO_SKIN2: u32 = 0xB875_7777;
const POSITIONS: u32 = 0x9132_9AE9;
const POSITIONS2: u32 = 0xB3A7_0D5E;
const INDICES: u32 = 0xEECD_C168;
const NORMALS_PACKED: u32 = 0x9CF3_F615;
const NORMALS_FLOAT: u32 = 0x38A5_81FE;
const TANGENTS_QUAT: u32 = 0xB95E_9A1B;
const TANGENTS_PACKED: u32 = 0xEE05_7252;
const MTL_NAME: u32 = 0x8335_3333;
/// Skinning, per vertex: four `u16` joints (into the skin's own bone list)
/// then four `u8` weights.
const BONE_MAP: u32 = 0x677C_7B23;
/// Skinning with eight influences (character skins): eight `u16` joints
/// then eight `u8` weights summing to 255.
const BONE_MAP_8: u32 = 0x6ECA_3708;

/// A geometry file's node tree.
#[derive(Debug, Clone, PartialEq)]
pub struct Mesh {
    pub nodes: Vec<MeshNode>,
}

/// One node of a [`Mesh`].
#[derive(Debug, Clone, PartialEq)]
pub struct MeshNode {
    pub name: String,
    /// Index into [`Mesh::nodes`]. A parent can come after its children.
    pub parent: Option<usize>,
    /// The node's user properties (`key=value` lines, e.g. `nonBreakable`).
    pub properties: String,
    /// m³ enclosed by the node's own triangles, in the file's units; 0 for
    /// a node without geometry.
    pub volume: f32,
    /// Placement relative to the parent node, 3 × 4 row-major (rotation /
    /// scale in the first three columns, translation in the fourth).
    pub transform: [[f32; 4]; 3],
}

/// Everything needed to draw a geometry file: its nodes, the vertex and
/// index streams, and which `.mtl` submaterial each part uses.
///
/// Vertex positions are in their node's space, and
/// [`submesh_transforms`](Self::submesh_transforms) says where the game draws
/// each submesh: at its node, or, in a `.cgf` that
/// [`ignores_nodes`](Self::ignores_nodes), as it is in the file. A file
/// without a node tree (`.skin`) has no nodes and every submesh's
/// [`Submesh::node`] is `None`.
///
/// ```no_run
/// let install = sc_discovery::discover_primary()?;
/// let assets = sc_extract::AssetSource::from_install(&install)?;
/// let g = sc_extract::MeshGeometry::read(
///     &assets,
///     "objects/spaceships/power_plants/small_component/aegs/powr_aegs_s01_pl03.cga",
/// )?;
/// println!("{} vertices, material {:?}", g.positions.len(), g.material);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MeshGeometry {
    pub nodes: Vec<MeshNode>,
    /// The `.mtl` the submeshes index into, as the `MtlName` chunk writes
    /// it: an archive path or a bare name (meaning the geometry file's own
    /// folder), without extension; `None` when the file names none. Resolve
    /// it with [`MeshGeometry::material_path`].
    pub material: Option<String>,
    pub positions: Vec<[f32; 3]>,
    /// Unit normals, one per vertex; empty when the file has none.
    pub normals: Vec<[f32; 3]>,
    /// Unit tangent plus bitangent sign in `w`; empty when the file has none.
    pub tangents: Vec<[f32; 4]>,
    pub uvs: Vec<[f32; 2]>,
    /// The second UV set, which materials with `UseUV2ForStencil` or
    /// `USE_UV2_FOR_MACRO_MAPS` read; empty when the file has none. Often
    /// a box projection at one unit per centimetre, so values reach ±1000.
    pub uvs2: Vec<[f32; 2]>,
    /// RGBA vertex colours; empty when the file has none.
    pub colors: Vec<[u8; 4]>,
    /// Skinning weights, one per vertex; empty for unskinned geometry.
    pub bone_weights: Vec<BoneWeights>,
    /// Triangle list, absolute vertex indices.
    pub indices: Vec<u32>,
    pub submeshes: Vec<Submesh>,
    /// The game draws the file's mesh without its node's transform, which
    /// then only places helpers: a `.cgf` that is not a compound (bit `0x20`
    /// of the `NodeMeshCombo` chunk's first word, `STATIC_OBJECT_COMPOUND`,
    /// which `CStatObj::Render` picks its path by). Files with one drawn
    /// node are mostly like that. The bytes do not say which kind of file
    /// they are, so [`parse`](Self::parse) leaves it `false`; the `read`
    /// functions set it.
    pub ignores_nodes: bool,
    /// The detail level the streams came from: 0 is the full mesh, and each
    /// level above has about half the triangles of the one before. See
    /// [`MeshGeometry::read_level`].
    pub level: u8,
}

/// Up to eight bones moving a skinned vertex.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BoneWeights {
    /// Indices into the bone list of the `.skin` the vertex belongs to
    /// ([`crate::Skeleton::read`] on the same file), not of the character's
    /// `.chr`: the two join by bone name.
    pub joints: [u16; 8],
    /// Weights out of 255 (they sum to 255); unused slots are 0. Files with
    /// four influences leave the last four empty.
    pub weights: [u8; 8],
}

/// A run of triangles drawn with one material.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Submesh {
    /// Index into the `.mtl` file's submaterials.
    pub material: u16,
    /// Index into [`MeshGeometry::nodes`].
    pub node: Option<usize>,
    /// The body zone a character mesh's piece belongs to, as [`zone_hash`] of
    /// the zone's name; `None` where the file lists no zones.
    pub zone: Option<u32>,
    /// First entry in [`MeshGeometry::indices`].
    pub first_index: u32,
    pub index_count: u32,
}

/// The hash a mesh names a body zone by: FNV-1a over the uppercased name and
/// its terminating NUL, as the game client computes it.
pub fn zone_hash(name: &str) -> u32 {
    name.bytes()
        .map(|b| b.to_ascii_uppercase())
        .chain(std::iter::once(0))
        .fold(0x811C_9DC5, |hash, byte| {
            (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
        })
}

impl Mesh {
    /// Read `path` and its companion stream file from the archive.
    pub fn read(assets: &AssetSource, path: &str) -> Result<Self> {
        let geometry = read_data(assets, path)?;
        let streams = read_data(assets, &format!("{path}m")).ok();
        Self::parse(&geometry, streams.as_deref())
    }

    /// Parse a geometry file and, if it has one, its companion streams file.
    /// Without streams every volume is 0.
    pub fn parse(geometry: &[u8], streams: Option<&[u8]>) -> Result<Self> {
        let mut nodes = parse_nodes(geometry)?;
        let volumes = match streams {
            Some(s) => node_volumes(s)?,
            None => node_volumes(geometry).unwrap_or_default(),
        };
        for (i, v) in volumes {
            if let Some(node) = nodes.get_mut(i) {
                node.volume += v as f32;
            }
        }
        Ok(Self { nodes })
    }

    /// The nodes whose parent is `index`.
    pub fn children(&self, index: usize) -> impl Iterator<Item = usize> + '_ {
        self.nodes
            .iter()
            .enumerate()
            .filter(move |(_, n)| n.parent == Some(index))
            .map(|(i, _)| i)
    }
}

impl MeshGeometry {
    /// The `.mtl` this geometry names, as an archive path with extension: a
    /// bare `MtlName` (no folder) is resolved next to `geometry_path`.
    pub fn material_path(&self, geometry_path: &str) -> Option<String> {
        Some(resolve_material(self.material.as_deref()?, geometry_path))
    }

    /// Read `path` and its companion stream file (`x.cga` → `x.cgam`,
    /// `x.skin` → `x.skinm`) from the archive.
    pub fn read(assets: &AssetSource, path: &str) -> Result<Self> {
        Self::read_at(assets, path, 0, Detail::Full)
    }

    /// [`read`](Self::read) for drawing without textures: positions, normals,
    /// indices, submeshes, nodes and the material name. `tangents`, `uvs`,
    /// `uvs2`, `colors` and `bone_weights` stay empty, which saves about a tenth of
    /// the read on a capital ship's hull (most of it is decompression).
    ///
    /// ```no_run
    /// let install = sc_discovery::discover_primary()?;
    /// let assets = sc_extract::AssetSource::from_install(&install)?;
    /// let g = sc_extract::MeshGeometry::read_shape(
    ///     &assets,
    ///     "objects/spaceships/power_plants/small_component/aegs/powr_aegs_s01_pl03.cga",
    /// )?;
    /// assert!(g.uvs.is_empty());
    /// println!("{} vertices", g.positions.len());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn read_shape(assets: &AssetSource, path: &str) -> Result<Self> {
        Self::read_at(assets, path, 0, Detail::Shape)
    }

    /// [`read`](Self::read) at one of the game's own detail levels: `level`
    /// if the file has it, else the nearest finer one, so a file is never
    /// coarser than asked. [`level`](Self::level) says which was read; a file
    /// without levels gives its full mesh. Levels share the full mesh's
    /// [`nodes`](Self::nodes), bone list and `.mtl`, but drop small nodes and
    /// some submeshes as they go.
    ///
    /// ```no_run
    /// let install = sc_discovery::discover_primary()?;
    /// let assets = sc_extract::AssetSource::from_install(&install)?;
    /// let g = sc_extract::MeshGeometry::read_level(
    ///     &assets,
    ///     "objects/spaceships/power_plants/small_component/aegs/powr_aegs_s01_pl03.cga",
    ///     2,
    /// )?;
    /// println!("level {}: {} triangles", g.level, g.indices.len() / 3);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn read_level(assets: &AssetSource, path: &str, level: u8) -> Result<Self> {
        Self::read_at(assets, path, level, Detail::Full)
    }

    /// [`read_shape`](Self::read_shape) at a detail level, chosen as
    /// [`read_level`](Self::read_level) does.
    pub fn read_shape_level(assets: &AssetSource, path: &str, level: u8) -> Result<Self> {
        Self::read_at(assets, path, level, Detail::Shape)
    }

    /// A level's `_lodN` metadata file has no node table: its streams are
    /// parsed against the full mesh's file, whose nodes they index.
    fn read_at(assets: &AssetSource, path: &str, level: u8, detail: Detail) -> Result<Self> {
        let geometry = read_data(assets, path)?;
        let ignores_nodes = is_cgf(path) && !is_compound(&geometry);
        for n in (1..=level.min(MAX_LEVEL)).rev() {
            let Some(streams) = level_streams(path, n) else {
                break;
            };
            match read_data(assets, &streams) {
                Ok(streams) => {
                    let mut g = Self::parse_detail(&geometry, Some(&streams), detail)?;
                    g.level = n;
                    g.ignores_nodes = ignores_nodes;
                    return Ok(g);
                }
                Err(Error::FileNotInP4k(_)) => {}
                Err(e) => return Err(e),
            }
        }
        let streams = read_data(assets, &format!("{path}m")).ok();
        let mut g = Self::parse_detail(&geometry, streams.as_deref(), detail)?;
        g.ignores_nodes = ignores_nodes;
        Ok(g)
    }

    /// Where the game draws each submesh, in the file's frame, in the order
    /// of [`submeshes`](Self::submeshes).
    ///
    /// ```no_run
    /// let install = sc_discovery::discover_primary()?;
    /// let assets = sc_extract::AssetSource::from_install(&install)?;
    /// let g = sc_extract::MeshGeometry::read_shape(&assets, "objects/space/3d/asteroid/asteroid02.cgf")?;
    /// for (submesh, m) in g.submeshes.iter().zip(g.submesh_transforms()) {
    ///     println!("material {} at {} {} {}", submesh.material, m[0][3], m[1][3], m[2][3]);
    /// }
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn submesh_transforms(&self) -> Vec<[[f32; 4]; 3]> {
        if self.ignores_nodes {
            return vec![IDENTITY; self.submeshes.len()];
        }
        let nodes = node_transforms(&self.nodes);
        let at = |s: &Submesh| s.node.and_then(|n| nodes.get(n).copied());
        (self.submeshes.iter())
            .map(|s| at(s).unwrap_or(IDENTITY))
            .collect()
    }

    /// The corners (lowest, highest) of the box around everything it draws,
    /// in the file's frame: how large the thing is. `None` without
    /// triangles. A skinned mesh is measured in its rest pose.
    ///
    /// ```no_run
    /// let install = sc_discovery::discover_primary()?;
    /// let assets = sc_extract::AssetSource::from_install(&install)?;
    /// let path = "objects/spaceships/power_plants/small_component/aegs/powr_aegs_s01_pl03.cga";
    /// if let Some([low, high]) = sc_extract::MeshGeometry::read_shape(&assets, path)?.bounds() {
    ///     println!("{:.2} m wide", high[0] - low[0]);
    /// }
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn bounds(&self) -> Option<[[f32; 3]; 2]> {
        let mut bounds: Option<[[f32; 3]; 2]> = None;
        for (s, m) in self.submeshes.iter().zip(self.submesh_transforms()) {
            let first = s.first_index as usize;
            let used = self.indices.get(first..first + s.index_count as usize)?;
            for &i in used {
                let q = *self.positions.get(i as usize)?;
                let p: [f32; 3] =
                    std::array::from_fn(|r| m[r][3] + (0..3).map(|k| m[r][k] * q[k]).sum::<f32>());
                let [low, high] = bounds.get_or_insert([p, p]);
                for k in 0..3 {
                    low[k] = low[k].min(p[k]);
                    high[k] = high[k].max(p[k]);
                }
            }
        }
        bounds
    }

    /// Parse a geometry file and, if it has one, its companion streams file.
    /// A file with neither a companion nor its own `IvoSkin2` chunk is
    /// helpers only (a seat-access point, a `$proxy_dummy`): its nodes, no
    /// vertices.
    pub fn parse(geometry: &[u8], streams: Option<&[u8]>) -> Result<Self> {
        Self::parse_detail(geometry, streams, Detail::Full)
    }

    fn parse_detail(geometry: &[u8], streams: Option<&[u8]>, detail: Detail) -> Result<Self> {
        let nodes = match parse_nodes(geometry) {
            Ok(nodes) => nodes,
            Err(_) if chunk(geometry, NODE_MESH_COMBO).is_err() => Vec::new(),
            Err(e) => return Err(e),
        };
        let material = own_material(geometry);
        let mut g = match streams {
            None if chunk(geometry, IVO_SKIN2).is_err() => MeshGeometry::default(),
            _ => parse_render_streams(streams.unwrap_or(geometry), detail)?,
        };
        g.nodes = nodes;
        g.material = material;
        for s in &mut g.submeshes {
            s.node = s.node.filter(|&n| n < g.nodes.len());
        }
        Ok(g)
    }
}

const IDENTITY: [[f32; 4]; 3] = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
];

/// Each node's transform relative to the file's root: the chain of
/// [`MeshNode::transform`]s from it up, whichever order the nodes are in.
/// This places helpers; where a mesh is drawn is
/// [`MeshGeometry::submesh_transforms`].
pub fn node_transforms(nodes: &[MeshNode]) -> Vec<[[f32; 4]; 3]> {
    let mut out: Vec<Option<[[f32; 4]; 3]>> = vec![None; nodes.len()];
    for start in 0..nodes.len() {
        // Up to the first ancestor that is done; a cycle ends the walk.
        let mut chain = Vec::new();
        let mut next = Some(start);
        while let Some(n) = next.filter(|&n| n < nodes.len() && chain.len() < nodes.len()) {
            if out[n].is_some() {
                break;
            }
            chain.push(n);
            next = nodes[n].parent;
        }
        for &n in chain.iter().rev() {
            let local = &nodes[n].transform;
            let parent = nodes[n].parent.and_then(|p| *out.get(p)?);
            out[n] = Some(parent.map_or(*local, |p| multiply(&p, local)));
        }
    }
    out.into_iter().map(|t| t.unwrap_or(IDENTITY)).collect()
}

/// `a × b`.
fn multiply(a: &[[f32; 4]; 3], b: &[[f32; 4]; 3]) -> [[f32; 4]; 3] {
    std::array::from_fn(|r| {
        std::array::from_fn(|c| {
            let turned: f32 = (0..3).map(|k| a[r][k] * b[k][c]).sum();
            if c == 3 { turned + a[r][3] } else { turned }
        })
    })
}

fn is_cgf(path: &str) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("cgf"))
}

/// `STATIC_OBJECT_COMPOUND` in the object flags the node table starts with.
fn is_compound(geometry: &[u8]) -> bool {
    let flags = chunk(geometry, NODE_MESH_COMBO).and_then(|d| Reader { d, p: 0 }.u32());
    flags.is_ok_and(|f| f & 0x20 != 0)
}

/// The `MtlName` chunk of a geometry file.
pub(crate) fn own_material(geometry: &[u8]) -> Option<String> {
    let d = chunk(geometry, MTL_NAME).ok()?;
    let name = d.get(..128.min(d.len()))?.split(|&b| b == 0).next()?;
    let name = String::from_utf8_lossy(name).trim().to_string();
    (!name.is_empty()).then_some(name)
}

/// A material name as an archive path with extension: a bare `MtlName` (no
/// folder) sits next to its geometry.
pub(crate) fn resolve_material(name: &str, geometry_path: &str) -> String {
    let name = name.replace('\\', "/");
    let name = if name.contains('/') {
        name
    } else {
        let geometry_path = geometry_path.replace('\\', "/");
        match geometry_path.rsplit_once('/') {
            Some((dir, _)) => format!("{dir}/{name}"),
            None => name,
        }
    };
    if name.to_ascii_lowercase().ends_with(".mtl") {
        name
    } else {
        format!("{name}.mtl")
    }
}

/// The game's coarsest detail level.
const MAX_LEVEL: u8 = 5;

/// Every file reading the geometry at `path` can look for.
pub(crate) fn geometry_files(path: &str) -> Vec<String> {
    let mut files = vec![path.to_string(), format!("{path}m")];
    files.extend((1..=MAX_LEVEL).filter_map(|n| level_streams(path, n)));
    files
}

/// The streams file of `path`'s detail level (`x.cga` → `x_lod2.cgam`);
/// `None` when the file name has no extension.
fn level_streams(path: &str, level: u8) -> Option<String> {
    let name = path.rfind(['/', '\\']).map_or(0, |i| i + 1);
    let dot = name + path[name..].rfind('.')?;
    Some(format!("{}_lod{level}{}m", &path[..dot], &path[dot..]))
}

/// Read an archive file by its DataCore-style path (`objects/…`), with or
/// without a `Data/` prefix.
pub(crate) fn read_data(assets: &AssetSource, path: &str) -> Result<Vec<u8>> {
    let path = path.trim_start_matches(['/', '\\']);
    let bare = ["Data/", "data/", "Data\\", "data\\"]
        .iter()
        .find_map(|p| path.strip_prefix(p))
        .unwrap_or(path);
    // Game files are all under `Data\`: asking that first saves a scan.
    let under_data = format!("Data\\{bare}");
    if let Some(b) = assets.try_read(&under_data)? {
        return Ok(b);
    }
    assets
        .try_read(bare)?
        .ok_or(Error::FileNotInP4k(under_data))
}

fn bad(what: &str) -> Error {
    Error::Mesh(what.to_string())
}

struct Reader<'a> {
    d: &'a [u8],
    p: usize,
}

impl<'a> Reader<'a> {
    fn bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        let b = self
            .d
            .get(self.p..self.p.checked_add(n).ok_or_else(|| bad("overflow"))?)
            .ok_or_else(|| bad("truncated"))?;
        self.p += n;
        Ok(b)
    }
    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(
            self.bytes(4)?.try_into().expect("4 bytes"),
        ))
    }
    fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(
            self.bytes(2)?.try_into().expect("2 bytes"),
        ))
    }
    fn skip(&mut self, n: usize) -> Result<()> {
        self.bytes(n).map(|_| ())
    }
}

/// `(type, offset)` of every chunk in an IVO file.
fn chunks(file: &[u8]) -> Result<Vec<(u32, usize)>> {
    if file.get(..4) != Some(IVO_MAGIC.as_slice()) {
        return Err(bad("not an IVO file"));
    }
    let mut r = Reader { d: file, p: 8 };
    let count = r.u32()? as usize;
    let table = r.u32()? as usize;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let mut e = Reader {
            d: file,
            p: table + i * 16,
        };
        let ty = e.u32()?;
        e.skip(4)?;
        let off = u64::from_le_bytes(e.bytes(8)?.try_into().expect("8 bytes")) as usize;
        out.push((ty, off));
    }
    Ok(out)
}

/// The chunk of `ty`, up to the next chunk.
pub(crate) fn chunk(file: &[u8], ty: u32) -> Result<&[u8]> {
    let all = chunks(file)?;
    let (_, off) = *all
        .iter()
        .find(|(t, _)| *t == ty)
        .ok_or_else(|| bad("chunk missing"))?;
    let end = all
        .iter()
        .map(|&(_, o)| o)
        .filter(|&o| o > off)
        .min()
        .unwrap_or(file.len());
    file.get(off..end).ok_or_else(|| bad("chunk out of range"))
}

/// The chunk of `ty` and everything after it in the file.
pub(crate) fn chunk_to_end(file: &[u8], ty: u32) -> Result<&[u8]> {
    let (_, off) = chunks(file)?
        .into_iter()
        .find(|(t, _)| *t == ty)
        .ok_or_else(|| bad("chunk missing"))?;
    file.get(off..).ok_or_else(|| bad("chunk out of range"))
}

/// Names, parents and properties from the `NodeMeshCombo` chunk.
pub(crate) fn parse_nodes(file: &[u8]) -> Result<Vec<MeshNode>> {
    let d = chunk(file, NODE_MESH_COMBO)?;
    let mut r = Reader { d, p: 0 };
    let _ = r.u32()?;
    let n = r.u32()? as usize;
    let _ = r.u32()?;
    let n_unknown = r.u32()? as usize;
    let n_material = r.u32()? as usize;
    let names_len = r.u32()? as usize;
    r.skip(8)?;
    let mut parents = Vec::with_capacity(n);
    let mut transforms = Vec::with_capacity(n);
    for _ in 0..n {
        // metadata (32), world-to-bone (48), bone-to-world (48), scale + id
        // (20), parent, geometry type, bbox (24), tail (32)
        r.skip(32 + 48)?;
        let mut m = [[0.0f32; 4]; 3];
        for row in &mut m {
            for v in row.iter_mut() {
                *v = f32::from_bits(r.u32()?);
            }
        }
        transforms.push(m);
        r.skip(20)?;
        let parent = r.u16()?;
        r.skip(2 + 24 + 32)?;
        parents.push((parent != 0xFFFF).then_some(parent as usize));
    }
    r.skip(32 + 2 * n_unknown + 2 * n_material)?;
    let names = strings(r.bytes(names_len)?, n);
    let properties = strings(&d[r.p..], n);
    Ok((0..n)
        .map(|i| MeshNode {
            name: names[i].lines().next().unwrap_or("").to_string(),
            parent: parents[i].filter(|&p| p < n && p != i),
            properties: properties[i].replace('\r', ""),
            volume: 0.0,
            transform: transforms[i],
        })
        .collect())
}

/// `n` NUL-terminated strings (missing ones empty).
fn strings(b: &[u8], n: usize) -> Vec<String> {
    let mut out: Vec<String> = b
        .split(|&c| c == 0)
        .take(n)
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect();
    out.resize(n, String::new());
    out
}

/// Volume enclosed by each node's submeshes in an `IvoSkin2` chunk.
fn node_volumes(file: &[u8]) -> Result<Vec<(usize, f64)>> {
    let d = chunk(file, IVO_SKIN2)?;
    let g32 = |p: usize| -> Result<u32> { Reader { d, p }.u32() };
    let gf = |p: usize| -> Result<f32> { Ok(f32::from_bits(g32(p)?)) };
    let vertices = g32(8)? as usize;
    let index_count = g32(12)? as usize;
    let submesh_count = g32(16)? as usize;
    let mut lo = [0.0f32; 3];
    let mut hi = [0.0f32; 3];
    for a in 0..3 {
        lo[a] = gf(48 + a * 4)?;
        hi[a] = gf(60 + a * 4)?;
    }
    let extra = g32(76)? as usize;

    let mut submeshes = Vec::with_capacity(submesh_count);
    for i in 0..submesh_count {
        let b = 168 + i * 48;
        submeshes.push((
            (g32(b)? >> 16) as usize,
            g32(b + 4)? as usize,
            g32(b + 8)? as usize,
            g32(b + 16)?,
        ));
    }

    let mut p = 168 + submesh_count * 48 + extra * 4;
    let (mut positions, mut indices) = (None, None);
    while p + 8 <= d.len() && (positions.is_none() || indices.is_none()) {
        let tag = g32(p)?;
        if tag == 0 {
            p += 4;
            continue;
        }
        let elem = g32(p + 4)? as usize;
        let start = p + 8;
        let count = if tag == INDICES {
            index_count
        } else {
            vertices
        };
        let size = elem * count;
        let known = matches!(tag, POSITIONS | POSITIONS2 | INDICES);
        let Some(s) = d.get(start..start + size) else {
            if known {
                return Err(bad("stream past chunk end"));
            }
            break;
        };
        match (tag, elem) {
            (POSITIONS | POSITIONS2, 16) => {
                positions = Some(
                    s.as_chunks::<16>()
                        .0
                        .iter()
                        .map(|v| {
                            std::array::from_fn(|a| {
                                let q =
                                    i16::from_le_bytes([v[a * 2], v[a * 2 + 1]]) as f32 / 32767.0;
                                q * ((hi[a] - lo[a]) / 2.0).max(1.0) + (hi[a] + lo[a]) / 2.0
                            })
                        })
                        .collect::<Vec<[f32; 3]>>(),
                )
            }
            (POSITIONS | POSITIONS2, 20) => {
                positions = Some(
                    s.as_chunks::<20>()
                        .0
                        .iter()
                        .map(|v| {
                            std::array::from_fn(|a| {
                                f32::from_le_bytes(v[a * 4..a * 4 + 4].try_into().expect("4 bytes"))
                            })
                        })
                        .collect::<Vec<[f32; 3]>>(),
                )
            }
            (POSITIONS | POSITIONS2, _) => return Err(bad("unknown position format")),
            (INDICES, 2) => {
                let mut v: Vec<u32> = s
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&b| u16::from_le_bytes(b) as u32)
                    .collect();
                for &(_, first, n, base) in &submeshes {
                    for x in v.iter_mut().skip(first).take(n) {
                        *x += base;
                    }
                }
                indices = Some(v);
            }
            (INDICES, _) => {
                indices = Some(
                    s.as_chunks::<4>()
                        .0
                        .iter()
                        .map(|&b| u32::from_le_bytes(b))
                        .collect(),
                )
            }
            _ => {}
        }
        p = start + size.next_multiple_of(8);
    }
    let positions = positions.ok_or_else(|| bad("no positions"))?;
    let indices = indices.ok_or_else(|| bad("no indices"))?;

    Ok(submeshes
        .iter()
        .map(|&(node, first, n, _)| {
            let tris = indices.get(first..first + n).unwrap_or(&[]);
            (node, enclosed_volume(&positions, tris))
        })
        .collect())
}

/// How much of the vertex streams to decode.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Detail {
    Full,
    /// Positions, normals and indices only.
    Shape,
}

/// Vertex and index streams of an `IvoSkin2` chunk; `nodes` and `material`
/// are left empty for the caller.
fn parse_render_streams(file: &[u8], detail: Detail) -> Result<MeshGeometry> {
    let full = detail == Detail::Full;
    let d = chunk(file, IVO_SKIN2)?;
    let g32 = |p: usize| -> Result<u32> { Reader { d, p }.u32() };
    let gf = |p: usize| -> Result<f32> { Ok(f32::from_bits(g32(p)?)) };
    let vertices = g32(8)? as usize;
    let index_count = g32(12)? as usize;
    let submesh_count = g32(16)? as usize;
    let mut lo = [0.0f32; 3];
    let mut hi = [0.0f32; 3];
    for a in 0..3 {
        lo[a] = gf(48 + a * 4)?;
        hi[a] = gf(60 + a * 4)?;
    }
    let extra = g32(76)? as usize;

    let zones_at = 168 + submesh_count * 48;
    let zones = (0..extra)
        .map(|i| g32(zones_at + i * 4))
        .collect::<Result<Vec<u32>>>()?;

    let mut submeshes = Vec::with_capacity(submesh_count);
    let mut page_bases = Vec::with_capacity(submesh_count);
    for i in 0..submesh_count {
        let b = 168 + i * 48;
        let w = g32(b)?;
        submeshes.push(Submesh {
            material: (w & 0xFFFF) as u16,
            node: Some((w >> 16) as usize),
            zone: zones.get((w >> 16) as usize).copied(),
            first_index: g32(b + 4)?,
            index_count: g32(b + 8)?,
        });
        page_bases.push(g32(b + 16)?);
    }

    let mut g = MeshGeometry {
        nodes: Vec::new(),
        material: None,
        positions: Vec::new(),
        normals: Vec::new(),
        tangents: Vec::new(),
        uvs: Vec::new(),
        uvs2: Vec::new(),
        colors: Vec::new(),
        bone_weights: Vec::new(),
        indices: Vec::new(),
        submeshes,
        ignores_nodes: false,
        level: 0,
    };
    let mut packed_normals: Option<Vec<[f32; 3]>> = None;
    let mut frames: Option<Vec<([f32; 3], [f32; 4])>> = None;
    let mut frame_normals: Option<Vec<[f32; 3]>> = None;
    let half: [f32; 3] = std::array::from_fn(|a| ((hi[a] - lo[a]) / 2.0).max(1.0));
    let middle: [f32; 3] = std::array::from_fn(|a| (hi[a] + lo[a]) / 2.0);

    let mut p = 168 + submesh_count * 48 + extra * 4;
    while p + 8 <= d.len() {
        let tag = g32(p)?;
        if tag == 0 {
            p += 4;
            continue;
        }
        let elem = g32(p + 4)? as usize;
        let start = p + 8;
        let count = if tag == INDICES {
            index_count
        } else {
            vertices
        };
        let size = elem * count;
        let Some(s) = d.get(start..start + size) else {
            if matches!(tag, POSITIONS | POSITIONS2 | INDICES) {
                return Err(bad("stream past chunk end"));
            }
            break;
        };
        match (tag, elem) {
            (POSITIONS | POSITIONS2, 16) => {
                g.positions = s
                    .as_chunks::<16>()
                    .0
                    .iter()
                    .map(|v| {
                        std::array::from_fn(|a| {
                            let q = i16::from_le_bytes([v[a * 2], v[a * 2 + 1]]) as f32 / 32767.0;
                            q * half[a] + middle[a]
                        })
                    })
                    .collect();
                if full {
                    let vs = s.as_chunks::<16>().0;
                    g.colors = vs.iter().map(|v| [v[10], v[9], v[8], v[11]]).collect();
                    g.uvs = vs.iter().map(|v| half2(&v[12..16])).collect();
                }
            }
            (POSITIONS | POSITIONS2, 20) => {
                g.positions = s
                    .as_chunks::<20>()
                    .0
                    .iter()
                    .map(|v| {
                        std::array::from_fn(|a| {
                            f32::from_le_bytes(v[a * 4..a * 4 + 4].try_into().expect("4 bytes"))
                        })
                    })
                    .collect();
                if full {
                    let vs = s.as_chunks::<20>().0;
                    g.colors = vs.iter().map(|v| [v[14], v[13], v[12], v[15]]).collect();
                    g.uvs = vs.iter().map(|v| half2(&v[16..20])).collect();
                }
            }
            (POSITIONS | POSITIONS2, _) => return Err(bad("unknown position format")),
            (INDICES, 2) => {
                g.indices = s
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&b| u16::from_le_bytes(b) as u32)
                    .collect();
                for (sm, &base) in g.submeshes.iter().zip(&page_bases) {
                    let first = sm.first_index as usize;
                    for x in g
                        .indices
                        .iter_mut()
                        .skip(first)
                        .take(sm.index_count as usize)
                    {
                        *x += base;
                    }
                }
            }
            (INDICES, _) => {
                g.indices = s
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|&b| u32::from_le_bytes(b))
                    .collect()
            }
            (NORMALS_FLOAT, 12) => {
                g.normals = s
                    .as_chunks::<12>()
                    .0
                    .iter()
                    .map(|v| {
                        normalize(std::array::from_fn(|a| {
                            f32::from_le_bytes(v[a * 4..a * 4 + 4].try_into().expect("4 bytes"))
                        }))
                    })
                    .collect()
            }
            (NORMALS_FLOAT, 4) if full => {
                g.uvs2 = s.as_chunks::<4>().0.iter().map(|v| half2(v)).collect();
            }
            (NORMALS_PACKED, 4) => {
                packed_normals = Some(
                    s.as_chunks::<4>()
                        .0
                        .iter()
                        .map(|&b| packed_unit_vector(u32::from_le_bytes(b)))
                        .collect(),
                )
            }
            (TANGENTS_QUAT, 8) => {
                let quaternion = |v: &[u8; 8]| -> [f32; 4] {
                    std::array::from_fn(|a| {
                        i16::from_le_bytes([v[a * 2], v[a * 2 + 1]]) as f32 / 32767.0
                    })
                };
                let vs = s.as_chunks::<8>().0;
                if full {
                    frames = Some(vs.iter().map(|v| qtangent(quaternion(v))).collect());
                } else {
                    frame_normals =
                        Some(vs.iter().map(|v| qtangent_normal(quaternion(v))).collect());
                }
            }
            (BONE_MAP | BONE_MAP_8, _) if !full => {}
            (BONE_MAP, 12) => {
                g.bone_weights = s
                    .as_chunks::<12>()
                    .0
                    .iter()
                    .map(|v| BoneWeights {
                        joints: std::array::from_fn(|i| {
                            if i < 4 {
                                u16::from_le_bytes([v[i * 2], v[i * 2 + 1]])
                            } else {
                                0
                            }
                        }),
                        weights: std::array::from_fn(|i| if i < 4 { v[8 + i] } else { 0 }),
                    })
                    .collect()
            }
            (BONE_MAP_8, 24) => {
                g.bone_weights = s
                    .as_chunks::<24>()
                    .0
                    .iter()
                    .map(|v| BoneWeights {
                        joints: std::array::from_fn(|i| {
                            u16::from_le_bytes([v[i * 2], v[i * 2 + 1]])
                        }),
                        weights: std::array::from_fn(|i| v[16 + i]),
                    })
                    .collect()
            }
            (TANGENTS_PACKED, 8) => {
                let vs = s.as_chunks::<8>().0;
                let frame = |v: &[u8; 8]| {
                    let t = u32::from_le_bytes(v[0..4].try_into().expect("4 bytes"));
                    let b = u32::from_le_bytes(v[4..8].try_into().expect("4 bytes"));
                    packed_frame(t, b)
                };
                if full {
                    frames = Some(vs.iter().map(frame).collect());
                } else {
                    frame_normals = Some(vs.iter().map(|v| frame(v).0).collect());
                }
            }
            _ => {}
        }
        p = start + size.next_multiple_of(8);
    }
    if g.positions.is_empty() {
        return Err(bad("no positions"));
    }
    if g.indices.is_empty() {
        return Err(bad("no indices"));
    }
    if g.normals.is_empty() {
        if let Some(n) = packed_normals {
            g.normals = n;
        } else if let Some(f) = &frames {
            g.normals = f.iter().map(|(n, _)| *n).collect();
        } else if let Some(n) = frame_normals {
            g.normals = n;
        }
    }
    if let Some(f) = frames {
        g.tangents = f.into_iter().map(|(_, t)| t).collect();
    }
    Ok(g)
}

/// Two little-endian IEEE half floats.
fn half2(b: &[u8]) -> [f32; 2] {
    [
        half(u16::from_le_bytes([b[0], b[1]])),
        half(u16::from_le_bytes([b[2], b[3]])),
    ]
}

fn half(h: u16) -> f32 {
    let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exp = (h >> 10) & 0x1F;
    let frac = (h & 0x3FF) as f32;
    sign * match exp {
        0 => frac * 2f32.powi(-24),
        31 if frac == 0.0 => f32::INFINITY,
        31 => f32::NAN,
        _ => (1.0 + frac / 1024.0) * 2f32.powi(exp as i32 - 15),
    }
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l > 1e-8 {
        v.map(|c| c / l)
    } else {
        [0.0, 0.0, 1.0]
    }
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// 15-15-1-1 packed unit vector: x, y biased by 0x3FFF, bit 30 = z negative.
fn packed_unit_vector(v: u32) -> [f32; 3] {
    let x = ((v & 0x7FFF) as i32 - 0x3FFF) as f32 / 16383.0;
    let y = (((v >> 15) & 0x7FFF) as i32 - 0x3FFF) as f32 / 16383.0;
    let z = (1.0 - x * x - y * y).max(0.0).sqrt();
    normalize([x, y, if (v >> 30) & 1 != 0 { -z } else { z }])
}

/// Normal and tangent from packed tangent + bitangent; bit 31 of the
/// tangent word is the bitangent sign.
fn packed_frame(t: u32, b: u32) -> ([f32; 3], [f32; 4]) {
    let (tv, bv) = (packed_unit_vector(t), packed_unit_vector(b));
    let sign = if t & 0x8000_0000 != 0 { -1.0 } else { 1.0 };
    let n = cross(tv, bv).map(|c| c * sign);
    (normalize(n), [tv[0], tv[1], tv[2], sign])
}

/// Normal and tangent from an SNorm quaternion (CryEngine `SPipQTangents`):
/// normal = column 2, negated when `w < 0`; tangent = column 0.
fn qtangent([x, y, z, w]: [f32; 4]) -> ([f32; 3], [f32; 4]) {
    let flip = if w < 0.0 { -1.0 } else { 1.0 };
    let t = normalize([
        1.0 - 2.0 * (y * y + z * z),
        2.0 * (x * y + w * z),
        2.0 * (x * z - w * y),
    ]);
    (qtangent_normal([x, y, z, w]), [t[0], t[1], t[2], flip])
}

fn qtangent_normal([x, y, z, w]: [f32; 4]) -> [f32; 3] {
    let flip = if w < 0.0 { -1.0 } else { 1.0 };
    normalize(
        [
            2.0 * (x * z + w * y),
            2.0 * (y * z - w * x),
            1.0 - 2.0 * (x * x + y * y),
        ]
        .map(|c| c * flip),
    )
}

/// Volume enclosed by triangles (divergence theorem); triangles with an
/// out-of-range index are skipped.
fn enclosed_volume(positions: &[[f32; 3]], indices: &[u32]) -> f64 {
    let at = |i: u32| positions.get(i as usize).map(|p| p.map(f64::from));
    indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter_map(|t| Some((at(t[0])?, at(t[1])?, at(t[2])?)))
        .map(|(a, b, c)| {
            a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                + a[2] * (b[0] * c[1] - b[1] * c[0])
        })
        .sum::<f64>()
        / 6.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zone_hash_uppercases_and_includes_the_terminator() {
        assert_eq!(zone_hash("vneck_zone"), 2_432_608_691);
        assert_eq!(zone_hash("VNECK_ZONE"), 2_432_608_691);
    }

    #[test]
    fn unit_cube_volume() {
        let p = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
        ];
        // outward-facing triangles
        let t = [
            0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7,
            6, 3, 0, 4, 3, 4, 7,
        ];
        assert!((enclosed_volume(&p, &t) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn a_submesh_is_drawn_at_its_node_unless_the_file_ignores_nodes() {
        let node = |parent, x: f32| MeshNode {
            name: String::new(),
            parent,
            properties: String::new(),
            volume: 0.0,
            transform: [[1.0, 0.0, 0.0, x], IDENTITY[1], IDENTITY[2]],
        };
        // The parent comes after its child.
        let mut g = MeshGeometry {
            nodes: vec![node(Some(1), 1.0), node(None, 10.0)],
            submeshes: vec![Submesh {
                material: 0,
                node: Some(0),
                zone: None,
                first_index: 0,
                index_count: 1,
            }],
            positions: vec![[0.5, 0.0, 0.0]],
            indices: vec![0],
            ..MeshGeometry::default()
        };
        assert_eq!(node_transforms(&g.nodes)[0][0][3], 11.0);
        assert_eq!(g.bounds().map(|b| b[0][0]), Some(11.5));
        g.ignores_nodes = true;
        assert_eq!(g.bounds().map(|b| b[0][0]), Some(0.5));
    }

    #[test]
    fn a_level_names_its_streams_after_the_file_not_the_folder() {
        assert_eq!(
            level_streams("objects/a/hull.cga", 2).as_deref(),
            Some("objects/a/hull_lod2.cgam")
        );
        assert_eq!(
            level_streams("Objects\\a.b\\body.skin", 1).as_deref(),
            Some("Objects\\a.b\\body_lod1.skinm")
        );
        assert_eq!(level_streams("objects/a.b/hull", 1), None);
    }

    #[test]
    fn bare_material_names_resolve_next_to_the_geometry() {
        let mut g = MeshGeometry {
            nodes: Vec::new(),
            material: Some("mgzn_mat".into()),
            positions: Vec::new(),
            normals: Vec::new(),
            tangents: Vec::new(),
            uvs: Vec::new(),
            uvs2: Vec::new(),
            colors: Vec::new(),
            bone_weights: Vec::new(),
            indices: Vec::new(),
            submeshes: Vec::new(),
            ignores_nodes: false,
            level: 0,
        };
        assert_eq!(
            g.material_path("objects/a/b/mgzn.cgf").as_deref(),
            Some("objects/a/b/mgzn_mat.mtl")
        );
        g.material = Some("Objects/x/y/z_mat".into());
        assert_eq!(
            g.material_path("objects/a/b/c.cgf").as_deref(),
            Some("Objects/x/y/z_mat.mtl")
        );
        g.material = None;
        assert_eq!(g.material_path("objects/a/b/c.cgf"), None);
    }

    #[test]
    fn rejects_non_ivo() {
        assert!(Mesh::parse(b"CrCh....", None).is_err());
    }
}
