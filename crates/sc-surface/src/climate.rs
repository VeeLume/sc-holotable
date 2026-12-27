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

    pub(crate) fn from_dds(texture: &Texture) -> Option<Self> {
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

    /// Bilinear as a graphics card reads a repeating texture: texel `i` lies
    /// at `(i + 0.5) / size`.
    pub(crate) fn blend(&self, [x, y]: [f64; 2]) -> Climate {
        let split = |at: f64, size: usize| {
            let at = at * size as f64 - 0.5;
            let texel = |i: f64| (i as i64).rem_euclid(size as i64) as usize;
            let first = at.floor();
            (texel(first), texel(first + 1.0), at - first)
        };
        let (west, east, fx) = split(x, self.width);
        let (north, south, fy) = split(y, self.height);
        let corners = [(west, north), (east, north), (west, south), (east, south)]
            .map(|(x, y)| self.texel(x, y));
        mixed(corners, fx, fy)
    }

    /// Bilinear on a map of the whole body. Texel `i` lies at `i / size`.
    pub(crate) fn sample(&self, [x, y]: [f64; 2]) -> Climate {
        let (x, y) = (x * self.width as f64, y * self.height as f64);
        let (fx, fy) = (x.fract(), y.fract());
        let (west, north) = (x as usize % self.width, (y as usize).min(self.height - 1));
        let (east, south) = ((west + 1) % self.width, (north + 1).min(self.height - 1));
        let corners = [(west, north), (east, north), (west, south), (east, south)]
            .map(|(x, y)| self.texel(x, y));
        mixed(corners, fx, fy)
    }
}

fn mixed(corners: [Climate; 4], fx: f64, fy: f64) -> Climate {
    [0, 1].map(|c| {
        (corners[0][c] * (1.0 - fx) + corners[1][c] * fx) * (1.0 - fy)
            + (corners[2][c] * (1.0 - fx) + corners[3][c] * fx) * fy
    })
}

/// Share of a block's second end value by a texel's code, of 257: with six
/// values between the ends, and with four. Not even steps: the client mixes
/// like a graphics card, and that decides which plants stand at a point.
const SHARES: [[u32; 8]; 2] = [
    [0, 257, 36, 72, 113, 144, 185, 221],
    [0, 257, 48, 96, 161, 209, 0, 0],
];

/// One texel of a BC4 block: two end values and 3 bits per texel.
fn channel(block: &[u8], texel: usize) -> f64 {
    let (a, b) = (u32::from(block[0]), u32::from(block[1]));
    let bits = (2..8)
        .rev()
        .fold(0u64, |bits, i| bits << 8 | u64::from(block[i]));
    let code = (bits >> (3 * texel) & 7) as usize;
    let few = a <= b;
    match code {
        6 if few => 0.0,
        7 if few => 255.0,
        _ => {
            let share = SHARES[usize::from(few)][code];
            f64::from((257 - share) * a + share * b) / 257.0
        }
    }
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
        let many = [255., 0., 219., 184., 143., 112., 71., 36.].map(|v: f64| v.round());
        let rounded = |b| all(b).iter().map(|v| v.round()).collect::<Vec<_>>();
        assert_eq!(rounded(block(255, 0)), many);
        assert_eq!(all(block(0, 0)), [0., 0., 0., 0., 0., 0., 0., 255.]);
        assert_eq!(all(block(9, 9))[..6], [9.; 6]);
        assert_eq!(
            rounded(block(0, 100)),
            [0., 100., 19., 37., 63., 81., 0., 255.]
        );
    }
}
