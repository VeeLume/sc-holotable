//! Humidity and temperature maps: BC5 textures, read a texel at a time.

use sc_extract::{AssetSource, Error, Result, Texture, TextureFormat};

/// `DXGI_FORMAT_BC5_UNORM`.
const BC5_UNORM: u32 = 83;

/// Humidity and temperature, each 0..255.
pub(crate) type Climate = [f64; 2];

/// A two-channel map, kept in its 4 x 4 blocks.
pub(crate) struct ClimateMap {
    width: usize,
    height: usize,
    /// Per block two channels of 8 bytes, row by row.
    blocks: Vec<[u8; 16]>,
}

impl ClimateMap {
    pub(crate) fn read(assets: &AssetSource, path: &str) -> Result<Self> {
        Self::from_dds(&Texture::read(assets, path)?)
            .ok_or_else(|| Error::Texture(format!("{path}: not a BC5 climate map")))
    }

    fn from_dds(texture: &Texture) -> Option<Self> {
        let (width, height) = (texture.width() as usize, texture.height() as usize);
        let whole = width > 0 && width.is_multiple_of(4) && height > 0 && height.is_multiple_of(4);
        if texture.format() != TextureFormat::Dxgi(BC5_UNORM) || !whole {
            return None;
        }
        let largest = texture.dds.get(148..148 + width * height)?;
        Some(Self {
            width,
            height,
            blocks: largest.as_chunks::<16>().0.to_vec(),
        })
    }

    fn texel(&self, x: usize, y: usize) -> Climate {
        let block = &self.blocks[y / 4 * (self.width / 4) + x / 4];
        let at = y % 4 * 4 + x % 4;
        let (humidity, temperature) = block.split_at(8);
        [channel(humidity, at), channel(temperature, at)]
    }

    /// The texel a point of a repeating tile lies in.
    pub(crate) fn nearest(&self, [x, y]: [f64; 2]) -> Climate {
        let texel = |at: f64, size: usize| {
            ((at * size as f64).floor() as i64).rem_euclid(size as i64) as usize
        };
        self.texel(texel(x, self.width), texel(y, self.height))
    }

    /// Bilinear on a map of the whole body. Texel `i` lies at `i / size`.
    pub(crate) fn sample(&self, [x, y]: [f64; 2]) -> Climate {
        let (x, y) = (x * self.width as f64, y * self.height as f64);
        let (fx, fy) = (x.fract(), y.fract());
        let (west, north) = (x as usize % self.width, (y as usize).min(self.height - 1));
        let (east, south) = ((west + 1) % self.width, (north + 1).min(self.height - 1));
        let corners = [(west, north), (east, north), (west, south), (east, south)]
            .map(|(x, y)| self.texel(x, y));
        [0, 1].map(|c| {
            (corners[0][c] * (1.0 - fx) + corners[1][c] * fx) * (1.0 - fy)
                + (corners[2][c] * (1.0 - fx) + corners[3][c] * fx) * fy
        })
    }
}

/// One texel of a BC4 block: two end values and 3 bits per texel.
fn channel(block: &[u8], texel: usize) -> f64 {
    let (a, b) = (u32::from(block[0]), u32::from(block[1]));
    let bits = (2..8)
        .rev()
        .fold(0u64, |bits, i| bits << 8 | u64::from(block[i]));
    let code = (bits >> (3 * texel) & 7) as u32;
    let value = match code {
        0 => a,
        1 => b,
        _ if a > b => ((8 - code) * a + (code - 1) * b) / 7,
        6 => 0,
        7 => 255,
        _ => ((6 - code) * a + (code - 1) * b) / 5,
    };
    f64::from(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_both_block_modes() {
        // Texels 0 to 7 with the codes 0 to 7.
        let codes = (0..8u64)
            .fold(0, |bits, i| bits | i << (3 * i))
            .to_le_bytes();
        let block = |a, b| [[a, b].as_slice(), &codes[..6]].concat();
        let all = |b: Vec<u8>| (0..8).map(|t| channel(&b, t)).collect::<Vec<_>>();
        assert_eq!(all(block(70, 0)), [70., 0., 60., 50., 40., 30., 20., 10.]);
        assert_eq!(all(block(0, 50)), [0., 50., 10., 20., 30., 40., 0., 255.]);
    }
}
