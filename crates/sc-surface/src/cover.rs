//! What kind of ground lies where.

use sc_extract::{Guid, RecordCollection};

use crate::Surface;
use crate::climate::{Climate, ClimateMap};
use crate::object_preset::{ObjectPreset, ObjectPresets};
use crate::planet::{Planet, PresetChoice, TextureLayers};
use crate::trig::map_coordinates;
use crate::vector::{Vector, unit};

/// Side of the tables from climate to ground.
const TABLE: usize = 128;
/// Side of those to colours.
const COLORS: usize = 64;
/// Where the close-up textures are.
const TEXTURES: &str = "Data/Textures/planets/surface";
/// Bare rock shows where the client's measure of it reaches this.
const ROCK_LEAST: f64 = 0.01;
/// How much a dry ecosystem keeps rock from showing.
const ROCK_HUMIDITY: f64 = 1.4;
/// Metres of ground the client gives one unit of its texture plane at the
/// equator, over two.
const PLANE: f64 = 32.0;
/// Tiles of a close-up texture in that unit.
const TILES: f64 = 24.0;

/// The kind of ground at a point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroundType<'a> {
    /// The game's name for how the ground is painted (`desert_grey_02`).
    /// Unique on a body only, and an internal name, not one to show.
    pub brush: Option<&'a str>,
    /// What grows and lies there: the GUID of an object preset, a file under
    /// `libs/objectpresets` ([`ObjectPresets`](crate::ObjectPresets)). Not a
    /// DataCore record.
    pub objects: Option<Guid>,
    /// The colour of the ground, sRGB, before any light falls on it: that of
    /// the [`Sun`](crate::Sun) changes it a lot. The game blends its close-up
    /// texture into it.
    pub color: [u8; 3],
    /// The close-up texture, an index into
    /// [`ground_textures`](Surface::ground_textures).
    pub texture: usize,
    /// The colour of bare rock there, sRGB, which the game shows on steep
    /// ground instead, with the first of the textures.
    pub rock_color: [u8; 3],
    /// Bare rock shows where the ground is at least this steep: 1 minus the
    /// cosine of its angle to the horizontal. `None` where it never does, in
    /// dry ecosystems. The game counts the bumps of
    /// [`GroundTexture::relief`] in by a fifth.
    pub rock_from: Option<f64>,
}

/// A texture of the ground seen close up: files to give to
/// [`Texture::read`](sc_extract::Texture::read).
///
/// [`Surface::texture_uv`] says how it lies on the ground. The game fades it
/// out between 50 m and 300 m from the camera.
///
/// # How the game blends it
///
/// It overlays [`color`](Self::color) on the colour of the ground, so that a
/// texture of middle grey changes nothing. For each channel, both in linear
/// light, with `a` the texture's (faded to `m`, which is sRGB 0.5) and `b`
/// that of [`GroundType::color`]:
///
/// ```text
/// x = sqrt(m)    a = sqrt(a)    b = sqrt(b)
/// c = a * b / x                            where a < x
/// c = (a + b - a * b - x) / (1 - x)        elsewhere
/// result = c * c
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroundTexture {
    /// Colour, sRGB.
    pub color: String,
    /// Normal map, with smoothness in its alpha.
    pub normal: String,
    /// Height map: the game raises the ground by up to 10 cm where it is 1,
    /// and lowers it as much where it is 0.
    pub height: String,
    /// Normal map of coarser bumps, which it lays over the ground 24 times as
    /// large, 12 times for bare rock.
    pub relief: String,
    /// The game's name for what the ground is made of (`rock_dense`), which
    /// picks footsteps and dust.
    pub surface_type: String,
}

/// A body's climate and what ground it makes.
pub(crate) struct Cover {
    climate: ClimateMap,
    /// Share of the ecosystems' climate, humidity and temperature.
    influence: [f64; 2],
    brushes: Vec<String>,
    /// Per brush, the presets to pick from.
    choices: Vec<Vec<PresetChoice>>,
    object_presets: Vec<Guid>,
    /// By the sea, per brush.
    coasts: Vec<Option<Guid>>,
    /// Heights over the radius, m: between the first two its ground cover
    /// replaces that of the ground, between the last two it adds to it.
    coast_heights: [f64; 3],
    /// Both by temperature, then humidity.
    brush_table: Vec<Vec<u8>>,
    object_table: Vec<Vec<u8>>,
    layer_table: Vec<Vec<u8>>,
    textures: Vec<GroundTexture>,
    /// How steep the ground is where bare rock begins.
    rock_slope: f64,
    /// Patches of ground cover along a side of the cube around the body, as a
    /// power of two.
    pub(crate) patch_level: i32,
    /// Red, green, blue and gloss.
    soil_colors: Vec<Vec<[u8; 4]>>,
    rock_colors: Vec<Vec<[u8; 4]>>,
}

/// Whether a table has the size the client reads.
fn square<T>(table: &[Vec<T>], side: usize) -> bool {
    table.len() == side && table.iter().all(|row| row.len() == side)
}

/// The colour for a climate as a graphics card reads it from an sRGB table:
/// between the four next to it, in linear light.
fn blended(table: &[Vec<[u8; 4]>], climate: Climate) -> [u8; 3] {
    let split = |c: f64| {
        let at = (c / 255.0 * COLORS as f64 - 0.5).clamp(0.0, (COLORS - 1) as f64);
        (at as usize, (at as usize + 1).min(COLORS - 1), at.fract())
    };
    let [(west, east, fx), (north, south, fy)] = climate.map(split);
    std::array::from_fn(|c| {
        let light = |x: usize, y: usize| to_linear(table[y][x][c]);
        let row = |y| light(west, y) * (1.0 - fx) + light(east, y) * fx;
        to_srgb(row(north) * (1.0 - fy) + row(south) * fy)
    })
}

/// Of an sRGB value, 0..1.
pub(crate) fn linear(c: f64) -> f64 {
    if c < 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// The sRGB value of light, 0..1.
pub(crate) fn srgb(light: f64) -> f64 {
    if light < 0.003_130_8 {
        light * 12.92
    } else {
        1.055 * light.powf(1.0 / 2.4) - 0.055
    }
}

fn to_linear(value: u8) -> f64 {
    linear(f64::from(value) / 255.0)
}

fn to_srgb(light: f64) -> u8 {
    (srgb(light) * 255.0).round() as u8
}

/// The close-up textures of a body.
fn textures(layers: &TextureLayers) -> Vec<GroundTexture> {
    (layers.ground.iter().enumerate())
        .map(|(i, layer)| {
            let file = |kind| format!("{TEXTURES}/ground/{}", layer.file.replace("_diff.", kind));
            let relief = (layers.relief.get((i / 2).min(14))).map_or("", |r| r.file.as_str());
            GroundTexture {
                color: file("_diff."),
                normal: file("_ddna."),
                height: file("_displ."),
                relief: format!("{TEXTURES}/medium/{relief}"),
                surface_type: layer.surface.clone(),
            }
        })
        .collect()
}

/// How steep the ground is where bare rock shows, by where it begins to and
/// the ecosystem's own humidity, 0..1.
fn rock_from(begins: f64, humidity: f64) -> Option<f64> {
    let share = 1.0 + (humidity - 1.0) * ROCK_HUMIDITY;
    let steep = begins + ROCK_LEAST * (1.0 - begins) / share;
    (share > 0.0 && steep <= 1.0).then_some(steep)
}

/// Row or column of the tables for a humidity or temperature.
fn texel(climate: f64) -> usize {
    ((climate * 257.0 + 0.499) as usize >> 9).min(TABLE - 1)
}

/// What decides which rocks and plants stand at a point.
#[derive(Clone, Copy)]
pub(crate) struct Growing {
    /// Indices of the brush and the object preset.
    pub(crate) kind: [usize; 2],
    /// Of the ecosystem alone.
    pub(crate) humidity: u8,
    pub(crate) temperature: u8,
    /// How dense things grow.
    growth: u8,
}

impl Growing {
    /// Whether the growth is in a range of 0..1.
    pub(crate) fn within(&self, range: [f64; 2]) -> bool {
        let [least, most] = range.map(|c| (c * 255.0) as u8);
        (least..=most).contains(&self.growth)
    }
}

impl Cover {
    /// `None` when the document's tables do not have the size the client
    /// reads.
    pub(crate) fn new(planet: Planet, climate: ClimateMap) -> Option<Self> {
        let (soil_colors, rock_colors) = (planet.soil_colors.mip1, planet.rock_colors.mip1);
        let kinds = [
            &planet.brush_table,
            &planet.object_table,
            &planet.layer_table,
        ];
        if !kinds.iter().all(|t| square(t, TABLE))
            || !square(&soil_colors, COLORS)
            || !square(&rock_colors, COLORS)
        {
            return None;
        }
        let general = planet.general;
        let layers = &general.layers;
        let (influence, textures) = (
            [layers.humidity / 255.0, layers.temperature / 255.0],
            textures(layers),
        );
        let coasts = (general.brushes.iter())
            .map(|b| {
                [b.surface.coast.guid, general.coast.guid]
                    .into_iter()
                    .find(|g| !g.is_empty())
            })
            .collect();
        let (brushes, choices) = (general.brushes.into_iter())
            .map(|b| (b.name, b.surface.presets))
            .unzip();
        Some(Self {
            climate,
            influence,
            brushes,
            choices,
            object_presets: general.object_presets,
            coasts,
            coast_heights: [general.coast_least, general.coast_from, general.coast_to],
            brush_table: planet.brush_table,
            object_table: planet.object_table,
            layer_table: planet.layer_table,
            textures,
            rock_slope: general.sphere.rock_slope,
            patch_level: general.sphere.depth + 9,
            soil_colors,
            rock_colors,
        })
    }

    /// The body's climate, moved by that of its ecosystems.
    fn moved(&self, global: Climate, local: Climate) -> Climate {
        [0, 1].map(|c| (global[c] + (local[c] - 127.5) * self.influence[c]).clamp(0.0, 255.0))
    }

    /// Indices of the brush and the object preset.
    fn kind(&self, climate: Climate) -> [usize; 2] {
        let [humidity, temperature] = climate.map(texel);
        [&self.brush_table, &self.object_table]
            .map(|table| usize::from(table[temperature][humidity]))
    }

    fn preset(&self, index: usize) -> Option<&Guid> {
        (self.object_presets.get(index)).filter(|guid| !guid.is_empty())
    }

    /// Every preset the body uses.
    pub(crate) fn presets<'a>(
        &self,
        presets: &'a ObjectPresets,
    ) -> impl Iterator<Item = &'a ObjectPreset> {
        (self.object_presets.iter()).filter_map(|guid| presets.get(guid))
    }

    /// Of every preset the body uses, those by the sea too; some twice.
    pub(crate) fn guids(&self) -> impl Iterator<Item = &Guid> {
        (self.object_presets.iter()).chain(self.coasts.iter().flatten())
    }

    /// Every preset that can stand on a kind of ground.
    pub(crate) fn choices(&self, [brush, object]: [usize; 2]) -> impl Iterator<Item = &Guid> {
        let choices = self.choices.get(brush).into_iter().flatten();
        (choices.filter(move |c| c.presets.first().is_some_and(|p| p.index == object as i64)))
            .flat_map(|c| &c.presets)
            .filter_map(|p| usize::try_from(p.index).ok())
            .chain([object])
            .filter_map(|index| self.preset(index))
    }

    /// The preset that grows by the sea on a brush as well as its own.
    pub(crate) fn coast(&self, brush: usize) -> Option<&Guid> {
        self.coasts.get(brush)?.as_ref()
    }

    /// Whether it grows at a height over the radius.
    pub(crate) fn on_coast(&self, height: f64) -> bool {
        let [_, from, to] = self.coast_heights;
        from < height && height < to
    }

    /// Whether its ground cover replaces that of the ground there.
    pub(crate) fn by_the_sea(&self, height: f64) -> bool {
        let [least, from, _] = self.coast_heights;
        least < height && height <= from
    }

    /// The preset at a point by its seed, and how many there are to pick
    /// from; `None` for no such list.
    pub(crate) fn pick(
        &self,
        [brush, object]: [usize; 2],
        seed: u32,
    ) -> (Option<&Guid>, Option<usize>) {
        let lists = self.choices.get(brush).map_or(&[][..], Vec::as_slice);
        let mut count = None;
        for k in 0..lists.len() {
            let list = &lists[seed.wrapping_add(k as u32) as usize % lists.len()].presets;
            if list.first().is_none_or(|p| p.index != object as i64) {
                continue;
            }
            count = Some(list.len());
            if list.len() < 2 {
                break;
            }
            let roll = seed % list.iter().map(|p| p.weight).sum::<u32>().max(1);
            let mut from = 0;
            for preset in list {
                // A roll right between two picks neither.
                if from < roll && roll < from + preset.weight {
                    if let Ok(index) = usize::try_from(preset.index) {
                        return (self.preset(index), count);
                    }
                    break;
                }
                from += preset.weight;
            }
        }
        (self.preset(object), count)
    }

    /// `climate` is the one things are placed by; `seen` the one the ground is
    /// drawn by, with the ecosystems' own humidity.
    fn at(&self, climate: Climate, (seen, local): (Climate, f64)) -> GroundType<'_> {
        let [brush, object] = self.kind(climate);
        let [humidity, temperature] = seen.map(texel);
        GroundType {
            brush: self.brushes.get(brush).map(String::as_str),
            objects: self.preset(object).copied(),
            color: blended(&self.soil_colors, seen),
            // Above are bits of the kind of footstep.
            texture: usize::from(self.layer_table[temperature][humidity] & 31),
            rock_color: blended(&self.rock_colors, seen),
            rock_from: rock_from(self.rock_slope, local / 255.0),
        }
    }
}

impl Surface {
    /// The kind of ground straight above or below a position in the body's
    /// frame.
    ///
    /// `None` when the surface was not read
    /// [with ground types](Self::read_with_ground_types), and on Nyx I, whose
    /// newer planet format picks its ground by another rule, which is not
    /// known here. The brush and its objects change from one texel to the
    /// next, a few metres; near a border a point can fall on the other side.
    /// Colours and texture are what the game draws there: they change
    /// smoothly, and not quite where the brush does.
    pub fn ground_type(&self, position: [f64; 3]) -> Option<GroundType<'_>> {
        let cover = self.cover.as_ref()?;
        let dir = unit(position);
        let uv = map_coordinates(dir);
        // The client places things by the nearest texel of an ecosystem, and
        // draws the ground by the four around a point: a patch of ripples a
        // metre wide on Pyro II is where that puts it. The body's own map it
        // reads the same way for both.
        let [h, t, seen_h, seen_t] = self.mix(dir, uv, |tile, at| {
            tile.climate.as_ref().map_or([127.5; 4], |c| {
                let ([h, t], [seen_h, seen_t]) = (c.nearest(at), c.blend(at));
                [h, t, seen_h, seen_t]
            })
        });
        let global = cover.climate.sample(uv);
        let climate = cover.moved(global, [h, t]);
        let seen = cover.moved(global, [seen_h, seen_t]);
        Some(cover.at(climate, (seen, seen_h)))
    }

    /// The close-up textures of the body's ground, bare rock first. Empty
    /// where [`ground_type`](Self::ground_type) is `None`. Not every one is in
    /// use.
    pub fn ground_textures(&self) -> &[GroundTexture] {
        self.cover.as_ref().map_or(&[], |c| &c.textures)
    }

    /// How the [close-up textures](Self::ground_textures) lie on the ground:
    /// texture coordinates of a position in the body's frame, 1 for a whole
    /// tile, which is 5.3 m at the poles and 2.7 m at the equator, where the
    /// two halves of the body mirror each other.
    pub fn texture_uv(&self, position: [f64; 3]) -> [f64; 2] {
        let [x, y, z] = unit(position);
        let tiles = (self.radius / PLANE).floor() * TILES;
        [x, y].map(|c| (c / (1.0 + z.abs()) * 0.5 + 0.5) * tiles)
    }

    pub(crate) fn growing(&self, cover: &Cover, position: Vector) -> Growing {
        let dir = unit(position);
        let uv = map_coordinates(dir);
        let [humidity, temperature, growth] = self.mix(dir, uv, |tile, at| {
            let [humidity, temperature] =
                tile.climate.as_ref().map_or([127.5; 2], |c| c.nearest(at));
            let growth = tile.growth.as_ref().map_or(255.0, |g| g.nearest(at));
            [humidity, temperature, growth]
        });
        let climate = cover.moved(cover.climate.sample(uv), [humidity, temperature]);
        // Whole numbers, but for what adding the shares up loses.
        let whole = |value: f64| (value + 1e-6) as u8;
        Growing {
            kind: cover.kind(climate),
            humidity: whole(humidity),
            temperature: whole(temperature),
            growth: whole(growth),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_blend_in_linear_light() {
        let mut table = vec![vec![[0, 0, 0, 0]; COLORS]; COLORS];
        for row in &mut table {
            row[COLORS - 1] = [255, 255, 255, 0];
        }
        // Climate of the middle of a texel, and of the border of two.
        let at = |texel: f64| [texel / COLORS as f64 * 255.0, 100.0];
        assert_eq!(blended(&table, at(63.5)), [255; 3]);
        assert_eq!(blended(&table, at(64.0)), [255; 3], "clamped");
        assert_eq!(blended(&table, at(62.5)), [0; 3]);
        assert_eq!(blended(&table, at(63.0)), [188; 3], "half the light");
    }

    #[test]
    fn dry_ground_hides_its_rock() {
        assert_eq!(rock_from(0.1, 0.2), None);
        let humid = rock_from(0.1, 1.0).expect("rock");
        assert!((humid - 0.109).abs() < 1e-12, "{humid}");
        assert!(rock_from(0.1, 0.5).expect("rock") > humid);
    }
}
