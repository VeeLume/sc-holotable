//! 16-bit single-channel maps.

use sc_extract::{AssetSource, Error, Result, Texture, TextureFormat};

/// `DXGI_FORMAT_R16_UNORM`.
const R16_UNORM: u32 = 56;

/// A 16-bit single-channel map, sampled as 0..1.
pub(crate) struct Map {
    width: usize,
    height: usize,
    texels: Vec<u16>,
}

/// How a map goes on past its north and south edge. East and west wrap.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Edge {
    /// A whole body: the last row stays.
    Clamp,
    /// A tile: it repeats.
    Repeat,
}

impl Map {
    /// Read a headerless big-endian square `.r16`, or an uncompressed 16-bit
    /// DDS under any other name.
    pub(crate) fn read(assets: &AssetSource, path: &str) -> Result<Self> {
        let raw16 = path
            .rsplit_once('.')
            .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("r16"));
        if raw16 {
            Self::from_r16(&assets.read_data(path)?)
        } else {
            Self::from_dds(&Texture::read(assets, path)?)
        }
        .ok_or_else(|| Error::Texture(format!("{path}: not a 16-bit height map")))
    }

    fn from_r16(raw: &[u8]) -> Option<Self> {
        let width = (raw.len() / 2).isqrt();
        let texels = raw.as_chunks::<2>().0;
        (width > 0 && width * width * 2 == raw.len()).then(|| Self {
            width,
            height: width,
            texels: texels.iter().map(|b| u16::from_be_bytes(*b)).collect(),
        })
    }

    fn from_dds(texture: &Texture) -> Option<Self> {
        let header = match texture.format() {
            TextureFormat::Uncompressed(16) => 128,
            TextureFormat::Dxgi(R16_UNORM) => 148,
            _ => return None,
        };
        let (width, height) = (texture.width() as usize, texture.height() as usize);
        let largest = texture.dds.get(header..header + width * height * 2)?;
        let texels = largest.as_chunks::<2>().0;
        (width * height > 0).then(|| Self {
            width,
            height,
            texels: texels.iter().map(|b| u16::from_le_bytes(*b)).collect(),
        })
    }

    /// The lowest texel, 0..1, of each cell when the map is cut into
    /// `columns` by `rows`, row by row.
    pub(crate) fn lowest_by_cell(
        &self,
        [columns, rows]: [usize; 2],
    ) -> impl Iterator<Item = f64> + '_ {
        let span = |i: usize, cells: usize, texels: usize| {
            let first = (i * texels / cells).min(texels - 1);
            first..((i + 1) * texels / cells).clamp(first + 1, texels)
        };
        (0..rows * columns).map(move |i| {
            let across = span(i % columns, columns, self.width);
            let lowest = span(i / columns, rows, self.height)
                .flat_map(|y| &self.texels[y * self.width..][across.clone()])
                .min();
            f64::from(*lowest.expect("a cell has a texel")) / 65_535.0
        })
    }

    /// Bilinear, 0..1. Texel `i` lies at `i / size`, not at its middle.
    pub(crate) fn sample(&self, [x, y]: [f64; 2], edge: Edge) -> f64 {
        let (x, y) = (x * self.width as f64, y * self.height as f64);
        let (left, top) = (x.floor(), y.floor());
        let (fx, fy) = (x - left, y - top);
        let column = |dx: i64| (left as i64 + dx).rem_euclid(self.width as i64) as usize;
        let row = |dy: i64| match edge {
            Edge::Repeat => (top as i64 + dy).rem_euclid(self.height as i64) as usize,
            Edge::Clamp => (top as i64 + dy).clamp(0, self.height as i64 - 1) as usize,
        };
        let (west, east) = (column(0), column(1));
        let line = |row: usize| {
            let at = |column: usize| f64::from(self.texels[row * self.width + column]);
            at(west) * (1.0 - fx) + at(east) * fx
        };
        (line(row(0)) * (1.0 - fy) + line(row(1)) * fy) / 65535.0
    }
}

/// How dense things grow on a tile, a byte per texel.
pub(crate) struct GrowthMap {
    width: usize,
    texels: Vec<u8>,
}

impl GrowthMap {
    /// Read a headerless square `.r8`. Full growth where the archive has no
    /// such file, which is a guess: the client's own default is not known.
    pub(crate) fn read(assets: &AssetSource, path: &str) -> Result<Self> {
        let texels = match assets.read_data(path) {
            Err(Error::FileNotInP4k(_)) => vec![255],
            texels => texels?,
        };
        let width = texels.len().isqrt();
        if width == 0 || width * width != texels.len() {
            return Err(Error::Texture(format!("{path}: not a square map")));
        }
        Ok(Self { width, texels })
    }

    /// The texel a point of a repeating tile lies in, 0..255.
    pub(crate) fn nearest(&self, at: [f64; 2]) -> f64 {
        let [x, y] = at.map(|c| {
            ((c * self.width as f64).floor() as i64).rem_euclid(self.width as i64) as usize
        });
        f64::from(self.texels[y * self.width + x])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_between_texels_and_past_the_edges() {
        let raw: Vec<u8> = [0u16, 65535, 0, 0].map(u16::to_be_bytes).concat();
        let map = Map::from_r16(&raw).unwrap();
        assert_eq!(map.sample([0.5, 0.0], Edge::Clamp), 1.0);
        assert_eq!(map.sample([0.25, 0.0], Edge::Clamp), 0.5);
        // Halfway from the last column back to the first.
        assert_eq!(map.sample([0.75, 0.0], Edge::Clamp), 0.5);
        // Below the last row: it stays, or the first one follows.
        assert_eq!(map.sample([0.5, 0.75], Edge::Clamp), 0.0);
        assert_eq!(map.sample([0.5, 0.75], Edge::Repeat), 0.5);
    }

    #[test]
    fn refuses_what_is_not_square() {
        assert!(Map::from_r16(&[0; 6]).is_none());
        assert!(Map::from_r16(&[]).is_none());
    }
}
