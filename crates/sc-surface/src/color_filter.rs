//! The colour filters the game lays over what a camera sees.

use sc_extract::{AssetSource, Error, Guid, Result, Texture, TextureFormat};

use crate::cover::{linear, srgb};
use crate::entity::{component, entities_of, number, position};
use crate::vector::{length, sub};

/// The entity class `ColorGradient`.
const COLOR_GRADIENT: &str = "8db33895-ea0e-4ce4-aded-706081c0bf8f";
/// `D3DFMT_A16B16G16R16F`, where a `FourCC` stands.
const HALF_FLOATS: [u8; 4] = [113, 0, 0, 0];
/// Size of a DDS header.
const HEADER: usize = 128;
/// Entries of a table along each axis.
const SIZE: usize = 32;
/// Entries of the older kind of chart along each axis.
const CHART: usize = 16;
/// The most light the table holds, and the bend of its axes.
const MOST: f64 = 25.0;
const BEND: f64 = 13.5;

/// One colour filter, and where the game lays it over the picture.
///
/// Most planets and moons have one for the ground and one for orbit. It
/// changes the look of everything, not only of the ground.
#[derive(Debug, Clone, PartialEq)]
pub struct ColorFilter {
    /// The picture it is read from, as the game's files name it. The name
    /// can be that of another body.
    pub file: String,
    /// Middle of the ball it holds in, in its container's frame, m.
    pub center: [f64; 3],
    /// Radius of that ball, m.
    pub reach: f64,
    /// Of several around a camera the highest holds.
    pub priority: i64,
    /// How long the game takes to fade it in, s.
    pub fade_time: f64,
    /// Red, green, blue; red runs fastest, then green.
    table: Vec<[f32; 3]>,
}

impl ColorFilter {
    /// The light that is seen in place of `light`.
    ///
    /// Both are linear, after exposure, so that 0.18 is a middle grey: a
    /// filter does different things to dark and to bright colours. The game
    /// applies it last, before it maps light to the screen. That map keeps
    /// the hue, so a curve that works on each channel by itself, as many
    /// film curves do, looks paler than the game.
    pub fn apply(&self, light: [f64; 3]) -> [f64; 3] {
        between::<SIZE>(light.map(axis), |[r, g, b]| {
            self.table[r + SIZE * (g + SIZE * b)].map(f64::from)
        })
    }
}

/// A table with `N` entries along each axis, read between them; `at` is
/// 0..1 along each.
fn between<const N: usize>(at: [f64; 3], entry: impl Fn([usize; 3]) -> [f64; 3]) -> [f64; 3] {
    let at = at.map(|c| c.clamp(0.0, 1.0) * (N - 1) as f64);
    let first = at.map(|c| (c as usize).min(N - 2));
    let mut out = [0.0; 3];
    for corner in 0..8 {
        let up = [corner & 1, corner >> 1 & 1, corner >> 2];
        let weight: f64 = (0..3)
            .map(|i| {
                let over = at[i] - first[i] as f64;
                if up[i] == 1 { over } else { 1.0 - over }
            })
            .product();
        let entry = entry([0, 1, 2].map(|i| first[i] + up[i]));
        for (out, entry) in out.iter_mut().zip(entry) {
            *out += weight * entry;
        }
    }
    out
}

/// Where light lies along a table's axis, 0..1, and back.
fn axis(light: f64) -> f64 {
    1.0 + ((light / MOST).clamp(0.0, 1.0) + (-BEND).exp2()).log2() / BEND
}

fn light(axis: f64) -> f64 {
    MOST * ((BEND * axis - BEND).exp2() - (-BEND).exp2())
}

/// The colour filters of one object container.
///
/// ```no_run
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// # let assets = sc_extract::AssetSource::from_install(&sc_discovery::discover_primary()?)?;
/// # let body: sc_locations::Body = todo!();
/// use sc_surface::ColorFilters;
///
/// let filters = ColorFilters::read(&assets, &body.container)?;
/// if let Some(filter) = filters.at([0.0, 0.0, body.radius + 2.0]) {
///     println!("grey looks like {:?} there", filter.apply([0.18; 3]));
/// }
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ColorFilters {
    /// Highest priority first, and of the same the one that reaches less far.
    filters: Vec<ColorFilter>,
}

impl ColorFilters {
    /// Those in a container itself: [`Body::container`] for a planet or
    /// moon, [`Sun::container`] for what holds in the rest of a system.
    ///
    /// [`Body::container`]: sc_locations::Body::container
    /// [`Sun::container`]: crate::Sun::container
    pub fn read(assets: &AssetSource, container: &str) -> Result<Self> {
        let class: Guid = COLOR_GRADIENT.parse().expect("a GUID");
        let mut filters = Vec::<ColorFilter>::new();
        for entity in entities_of(assets, container, class)? {
            let Some(params) = component(&entity, "ColorGradientComponentParams") else {
                continue;
            };
            let Some(file) = params.attr("texturePath").filter(|f| !f.is_empty()) else {
                continue;
            };
            let known = filters.iter().find(|f| f.file == file);
            let table = match known.map(|f| f.table.clone()) {
                Some(table) => table,
                None => table(&Texture::read(assets, file)?)
                    .ok_or_else(|| Error::Texture(format!("{file}: not a colour filter")))?,
            };
            filters.push(ColorFilter {
                file: file.to_string(),
                center: position(&entity),
                reach: number(params, "radius").unwrap_or(0.0),
                priority: number(params, "priority").unwrap_or(0.0) as i64,
                fade_time: number(params, "fadeInTime").unwrap_or(0.5),
                table,
            });
        }
        filters.sort_by(|a, b| (b.priority.cmp(&a.priority)).then(a.reach.total_cmp(&b.reach)));
        Ok(Self { filters })
    }

    /// The one that holds for a camera at `position`, in the container's
    /// frame, m. The game fades from one to the next as a camera moves.
    pub fn at(&self, position: [f64; 3]) -> Option<&ColorFilter> {
        self.iter()
            .find(|f| length(sub(position, f.center)) <= f.reach)
    }

    /// All of them, highest priority first.
    pub fn iter(&self) -> impl Iterator<Item = &ColorFilter> {
        self.filters.iter()
    }
}

fn table(texture: &Texture) -> Option<Vec<[f32; 3]>> {
    let size = (texture.width() as usize, texture.height() as usize);
    let pixels = texture.dds.get(HEADER..)?;
    match texture.format() {
        // As it is: slices of blue beside each other.
        TextureFormat::FourCc(HALF_FLOATS) if size == (SIZE * SIZE, SIZE) => {
            let halves = pixels.get(..SIZE * SIZE * SIZE * 8)?.as_chunks::<8>().0;
            let at = |[r, g, b]: [usize; 3]| {
                let p = halves[g * SIZE * SIZE + b * SIZE + r];
                [0, 1, 2].map(|i| half(u16::from_le_bytes([p[2 * i], p[2 * i + 1]])))
            };
            Some(entries().map(at).collect())
        }
        // The older kind works on screen colours: the game turns it into the
        // same table, with bright light pressed into the range of a screen.
        TextureFormat::Uncompressed(32) if size == (CHART * CHART, CHART) => {
            let pixels = pixels.get(..CHART * CHART * CHART * 4)?.as_chunks::<4>().0;
            let mask = |i: usize| {
                let mask = texture.dds[92 + 4 * i..96 + 4 * i]
                    .try_into()
                    .expect("4 bytes");
                u32::from_le_bytes(mask).trailing_zeros() as usize / 8
            };
            let order = [0, 1, 2].map(mask);
            if order.iter().any(|&byte| byte > 2) {
                return None;
            }
            let chart = |[r, g, b]: [usize; 3]| {
                let p = pixels[g * CHART * CHART + b * CHART + r];
                order.map(|byte| f64::from(p[byte]) / 255.0)
            };
            let at = |entry: [usize; 3]| {
                let color = entry.map(|i| light(i as f64 / (SIZE - 1) as f64));
                let most = color.into_iter().fold(1e-6, f64::max);
                let scale = pressed(most) / most;
                let seen = between::<CHART>(color.map(|c| srgb(c * scale)), chart);
                seen.map(|c| (linear(c) / scale) as f32)
            };
            Some(entries().map(at).collect())
        }
        _ => None,
    }
}

/// Red, green and blue of every entry, in a table's order.
fn entries() -> impl Iterator<Item = [usize; 3]> {
    (0..SIZE * SIZE * SIZE).map(|i| [i % SIZE, i / SIZE % SIZE, i / SIZE / SIZE])
}

/// Bright light pressed below 1.
fn pressed(light: f64) -> f64 {
    const FROM: f64 = 0.2;
    if light < FROM {
        light
    } else {
        FROM + (1.0 - FROM) * (1.0 - (-(light - FROM) / (1.0 - FROM)).exp())
    }
}

/// A 16 bit float.
fn half(bits: u16) -> f32 {
    let (exponent, fraction) = (bits >> 10 & 31, f32::from(bits & 0x3FF));
    let size = match exponent {
        0 => fraction * 2f32.powi(-24),
        31 => f32::MAX,
        e => (1.0 + fraction / 1024.0) * 2f32.powi(i32::from(e) - 15),
    };
    if bits >> 15 == 1 { -size } else { size }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dds(
        width: usize,
        height: usize,
        four_cc: [u8; 4],
        masks: [u32; 3],
        pixels: Vec<u8>,
    ) -> Texture {
        let mut dds = vec![0; HEADER];
        dds[..4].copy_from_slice(b"DDS ");
        dds[12..16].copy_from_slice(&(height as u32).to_le_bytes());
        dds[16..20].copy_from_slice(&(width as u32).to_le_bytes());
        dds[84..88].copy_from_slice(&four_cc);
        dds[88..92].copy_from_slice(&32u32.to_le_bytes());
        for (i, mask) in masks.iter().enumerate() {
            dds[92 + 4 * i..96 + 4 * i].copy_from_slice(&mask.to_le_bytes());
        }
        dds.extend(pixels);
        Texture { dds, alpha: None }
    }

    fn filter(texture: &Texture) -> ColorFilter {
        ColorFilter {
            file: String::new(),
            center: [0.0; 3],
            reach: 1.0,
            priority: 0,
            fade_time: 0.0,
            table: table(texture).expect("a filter"),
        }
    }

    /// A chart that changes nothing, stored blue first.
    fn plain_chart() -> Texture {
        let pixels = (0..CHART).flat_map(|g| {
            (0..CHART * CHART)
                .flat_map(move |x| [x / CHART, g, x % CHART, 15].map(|c| (c * 17) as u8))
        });
        let masks = [0xFF_0000, 0xFF00, 0xFF];
        dds(CHART * CHART, CHART, [0; 4], masks, pixels.collect())
    }

    #[test]
    fn a_plain_chart_changes_nothing() {
        let filter = filter(&plain_chart());
        for light in [[0.4, 0.05, 0.03], [0.02, 0.3, 0.18], [3.0, 1.0, 0.2]] {
            let seen = filter.apply(light);
            for (seen, light) in seen.iter().zip(light) {
                assert!((seen / light - 1.0).abs() < 0.05, "{seen} for {light}");
            }
        }
    }

    #[test]
    fn a_table_of_halves_keeps_its_channels() {
        // Red doubled, green as it is, blue gone; 0x4000 is 2.0.
        let entry = |i: usize| (light(i as f64 / 31.0) * 1024.0).round() / 1024.0;
        let half_of = |v: f64| -> u16 {
            if v <= 0.0 {
                return 0;
            }
            let e = v.log2().floor().max(-14.0);
            ((e + 15.0) as u16) << 10 | (((v / e.exp2() - 1.0) * 1024.0) as u16 & 0x3FF)
        };
        let mut pixels = Vec::new();
        for g in 0..SIZE {
            for x in 0..SIZE * SIZE {
                for v in [entry(x % SIZE) * 2.0, entry(g), 0.0, 1.0] {
                    pixels.extend(half_of(v).to_le_bytes());
                }
            }
        }
        let filter = filter(&dds(SIZE * SIZE, SIZE, HALF_FLOATS, [0; 3], pixels));
        let [r, g, b] = filter.apply([1.0, 2.0, 3.0]);
        assert!(
            (r - 2.0).abs() < 0.1 && (g - 2.0).abs() < 0.1 && b == 0.0,
            "{r} {g} {b}"
        );
    }

    #[test]
    fn halves() {
        assert_eq!(half(0x3C00), 1.0);
        assert_eq!(half(0xC000), -2.0);
        assert_eq!(half(0x0001), 2f32.powi(-24));
    }

    #[test]
    fn the_highest_priority_in_reach_holds() {
        let plain = filter(&plain_chart());
        let of = |priority, reach| ColorFilter {
            priority,
            reach,
            ..plain.clone()
        };
        let filters = ColorFilters {
            filters: vec![of(10, 100.0), of(5, 1000.0)],
        };
        let at = |x| filters.at([x, 0.0, 0.0]).map(|f| f.priority);
        assert_eq!([at(50.0), at(500.0), at(5000.0)], [Some(10), Some(5), None]);
    }
}
