//! The navigation meshes an object container carries: the walkable floor the
//! game's AI uses, cooked per `NavigationArea` entity ([`NavigationMesh`]).
//!
//! Layout of a `.soc`'s chunk `0x0008` (little endian; read from the data,
//! not from the client; every chunk of LIVE 5.0 ends where it says):
//!
//! - the area's `EntityCryGUID` (16 bytes), the `u16` version (2 to 8 seen)
//!   and a `u16` 7; from version 4 a `u16` count of annotation types with
//!   `u16` + 16 bytes each, a `u32` hash and a `u32` 0; the `u32` mesh count;
//! - an area without floor: one `u8` agent type per mesh and nothing more;
//! - else per mesh the `u8` agent type, two lists (one up to version 4) of
//!   volume GUIDs (`u32` count, 16 bytes each), from version 7 a `u16` kind
//!   (0: a mesh; the other is a volume for flying, in 12 asteroid fields,
//!   not read), `u32 × 3` tile size and `f32 × 3` voxel size in metres, the
//!   `u32` tile count and the `u32` island count;
//! - per tile its `i32 × 3` index (`i16 × 3` in version 2), a `u32` hash, a
//!   `u16` count of triangles (`u16 × 3` vertices, `u16` links, `u32`
//!   island and from version 4 a `u32` annotation), a `u16` count of
//!   vertices (`u16 × 3`, in 1/2048 m), a `u16` count of `u16` links and a
//!   `u16` 0.
//!
//! A vertex stands at tile index × tile size + vertex / 2048, in the frame
//! of the `NavigationArea` entity: apply that entity's placement.
//!
//! ```no_run
//! use sc_extract::{AssetSource, NavigationMesh, Socpak};
//!
//! let install = sc_discovery::discover_primary()?;
//! let assets = AssetSource::from_install(&install)?;
//! let path = "objectcontainers/pu/hangars/selfland/hangar_selfland_single.socpak";
//! let mut pak = Socpak::open(assets.read_data(path)?)?;
//! for i in 0..pak.len() {
//!     for floor in NavigationMesh::read_all(&pak.read(i)?)? {
//!         println!("{}: {} triangles", floor.area, floor.triangles.len());
//!     }
//! }
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use crate::error::{Error, Result};
use crate::object_container::chunks_of;
use crate::svarog_common::CigGuid as Guid;

/// CrCh chunk type of a `NavigationArea`'s meshes.
const NAVIGATION: u16 = 0x0008;

/// The floor of one `NavigationArea` for one agent type, in that entity's
/// frame. It keeps an agent's radius away from walls and is cut at closed
/// doors; it also covers walkable tops of props and ceilings.
#[derive(Debug, Clone, PartialEq)]
pub struct NavigationMesh {
    /// The `NavigationArea` entity's `EntityCryGUID`.
    pub area: Guid,
    /// The agent type it was cooked for; what a number stands for is not in
    /// the file. Most areas have type 1, some 2 and 3 with it (3 on a
    /// coarser voxel); 17 and 33 are rare and can stand alone.
    pub agent: u8,
    pub positions: Vec<[f32; 3]>,
    pub triangles: Vec<NavigationTriangle>,
}

/// One triangle of a [`NavigationMesh`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NavigationTriangle {
    /// Indices into [`NavigationMesh::positions`].
    pub vertices: [u32; 3],
    /// Triangles with the same number are connected.
    pub island: u32,
}

impl NavigationMesh {
    /// Every mesh of a `.soc` that has triangles; empty for any other file
    /// and for a container without walkable floor.
    pub fn read_all(soc: &[u8]) -> Result<Vec<Self>> {
        let mut out = Vec::new();
        for chunk in chunks_of(soc, NAVIGATION)? {
            out.extend(Self::parse(chunk)?);
        }
        Ok(out)
    }

    /// Parse one chunk payload: the meshes that have triangles, one per
    /// agent type.
    pub fn parse(chunk: &[u8]) -> Result<Vec<Self>> {
        let mut r = Reader {
            d: chunk,
            p: 0,
            version: 0,
        };
        let area = cry_guid(r.array()?);
        r.version = r.u16()?;
        if !(2..=8).contains(&r.version) {
            return Err(bad(&format!("unknown version {}", r.version)));
        }
        r.skip(2)?;
        if r.version >= 4 {
            let annotations = r.u16()?;
            r.skip(18 * usize::from(annotations) + 8)?;
        }
        let count = r.u32()? as usize;
        let mut out = Vec::new();
        if chunk.len() - r.p == count {
            return Ok(out);
        }
        for _ in 0..count {
            let Some(mesh) = r.mesh(area)? else {
                // Where a flight volume ends is not known.
                return Ok(out);
            };
            if !mesh.triangles.is_empty() {
                out.push(mesh);
            }
        }
        if r.p != chunk.len() {
            return Err(bad(&format!("{} bytes left over", chunk.len() - r.p)));
        }
        Ok(out)
    }
}

/// Sixteen bytes in CryGUID order as the text of an `EntityCryGUID` spells
/// them, so the two compare equal once parsed.
fn cry_guid(b: [u8; 16]) -> Guid {
    let high = u64::from_le_bytes(b[..8].try_into().expect("8 bytes"));
    let low = u64::from_le_bytes(b[8..].try_into().expect("8 bytes"));
    format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        high >> 32,
        (high >> 16) & 0xFFFF,
        high & 0xFFFF,
        low >> 48,
        low & 0xFFFF_FFFF_FFFF
    )
    .parse()
    .expect("a well-formed GUID")
}

fn bad(what: &str) -> Error {
    Error::ChunkContainer(format!("navigation mesh: {what}"))
}

struct Reader<'a> {
    d: &'a [u8],
    p: usize,
    version: u16,
}

impl Reader<'_> {
    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let end = self.p + N;
        let b = self.d.get(self.p..end).ok_or_else(|| bad("truncated"))?;
        self.p = end;
        Ok(b.try_into().expect("N bytes"))
    }

    fn skip(&mut self, n: usize) -> Result<()> {
        let end = self.p.checked_add(n).filter(|&e| e <= self.d.len());
        self.p = end.ok_or_else(|| bad("truncated"))?;
        Ok(())
    }

    fn u16(&mut self) -> Result<u16> {
        self.array().map(u16::from_le_bytes)
    }

    fn u32(&mut self) -> Result<u32> {
        self.array().map(u32::from_le_bytes)
    }

    /// `None` for a flight volume.
    fn mesh(&mut self, area: Guid) -> Result<Option<NavigationMesh>> {
        let [agent] = self.array()?;
        for _ in 0..if self.version >= 5 { 2 } else { 1 } {
            let volumes = self.u32()? as usize;
            self.skip(volumes.checked_mul(16).ok_or_else(|| bad("overflow"))?)?;
        }
        if self.version >= 7 && self.u16()? != 0 {
            return Ok(None);
        }
        let tile = [self.u32()?, self.u32()?, self.u32()?];
        self.skip(12)?;
        let tiles = self.u32()?;
        self.skip(4)?;
        let mut mesh = NavigationMesh {
            area,
            agent,
            positions: Vec::new(),
            triangles: Vec::new(),
        };
        for _ in 0..tiles {
            self.tile(tile, &mut mesh)?;
        }
        Ok(Some(mesh))
    }

    fn tile(&mut self, size: [u32; 3], mesh: &mut NavigationMesh) -> Result<()> {
        let mut corner = [0.0f32; 3];
        for (c, size) in corner.iter_mut().zip(size) {
            let index = if self.version == 2 {
                f32::from(self.u16()?.cast_signed())
            } else {
                self.u32()?.cast_signed() as f32
            };
            *c = index * size as f32;
        }
        self.skip(4)?;
        let first = mesh.positions.len() as u32;
        let triangles = mesh.triangles.len();
        for _ in 0..self.u16()? {
            let vertices = [self.u16()?, self.u16()?, self.u16()?].map(|v| first + u32::from(v));
            self.skip(2)?;
            let island = self.u32()?;
            if self.version >= 4 {
                self.skip(4)?;
            }
            mesh.triangles.push(NavigationTriangle { vertices, island });
        }
        for _ in 0..self.u16()? {
            let v = [self.u16()?, self.u16()?, self.u16()?];
            mesh.positions.push(std::array::from_fn(|k| {
                corner[k] + f32::from(v[k]) / 2048.0
            }));
        }
        let count = mesh.positions.len() as u32;
        if (mesh.triangles[triangles..].iter()).any(|t| t.vertices.iter().any(|&v| v >= count)) {
            return Err(bad("vertex out of range"));
        }
        let links = self.u16()?;
        self.skip(2 * usize::from(links) + 2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: &str = "49f55875-e677-d790-12d8-2515d99d8ea0";

    /// One annotation type, one mesh with one tile (index 1, 0, -1) of one
    /// triangle.
    fn chunk() -> Vec<u8> {
        let mut d = Vec::new();
        d.extend(0x49f5_5875_e677_d790u64.to_le_bytes());
        d.extend(0x12d8_2515_d99d_8ea0u64.to_le_bytes());
        for v in [8u16, 7, 1, 0] {
            d.extend(v.to_le_bytes());
        }
        d.extend([0; 16 + 8]);
        d.extend(1u32.to_le_bytes());
        d.push(1);
        d.extend(1u32.to_le_bytes());
        d.extend([0; 16]);
        d.extend(0u32.to_le_bytes());
        d.extend(0u16.to_le_bytes());
        for v in [12u32; 3] {
            d.extend(v.to_le_bytes());
        }
        for v in [0.125f32; 3] {
            d.extend(v.to_le_bytes());
        }
        d.extend(1u32.to_le_bytes());
        d.extend(1u32.to_le_bytes());
        for v in [1i32, 0, -1, 0] {
            d.extend(v.to_le_bytes());
        }
        for v in [1u16, 0, 1, 2, 0] {
            d.extend(v.to_le_bytes());
        }
        d.extend(7u32.to_le_bytes());
        d.extend(0u32.to_le_bytes());
        for v in [3u16, 0, 0, 0, 2048, 0, 0, 0, 1024, 4096, 1, 9, 0] {
            d.extend(v.to_le_bytes());
        }
        d
    }

    #[test]
    fn places_a_tile_in_the_areas_frame() {
        let meshes = NavigationMesh::parse(&chunk()).unwrap();
        let [mesh] = &meshes[..] else {
            panic!("{meshes:?}")
        };
        assert_eq!(mesh.area, AREA.parse().unwrap());
        assert_eq!(mesh.agent, 1);
        assert_eq!(
            mesh.positions,
            [[12.0, 0.0, -12.0], [13.0, 0.0, -12.0], [12.0, 0.5, -10.0]]
        );
        let [t] = mesh.triangles[..] else {
            panic!("{mesh:?}")
        };
        assert_eq!((t.vertices, t.island), ([0, 1, 2], 7));
    }

    #[test]
    fn refuses_what_does_not_end_where_it_should() {
        let mut long = chunk();
        long.push(0);
        assert!(NavigationMesh::parse(&long).is_err());
        let short = chunk();
        assert!(NavigationMesh::parse(&short[..short.len() - 1]).is_err());
    }
}
