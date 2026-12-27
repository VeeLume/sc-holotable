//! What kind of ground lies where.

use sc_extract::{Guid, RecordCollection};

use crate::Surface;
use crate::climate::{Climate, ClimateMap};
use crate::object_preset::{ObjectPreset, ObjectPresets};
use crate::planet::{Planet, PresetChoice};
use crate::trig::map_coordinates;
use crate::vector::{Vector, unit};

/// Side of the two tables from climate to ground.
const TABLE: usize = 128;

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
    /// The colour of the ground, sRGB. The game blends its close-up textures
    /// into it.
    pub color: [u8; 3],
    /// The colour of bare rock there, sRGB, which the game shows on steep
    /// ground. How steep is not read.
    pub rock_color: [u8; 3],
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
    /// Heights over the radius it stands between, m.
    coast_heights: [f64; 2],
    /// Both by temperature, then humidity.
    brush_table: Vec<Vec<u8>>,
    object_table: Vec<Vec<u8>>,
    /// Red, green, blue and gloss.
    soil_colors: Vec<Vec<[u8; 4]>>,
    rock_colors: Vec<Vec<[u8; 4]>>,
}

/// Whether a table has the size the client reads.
fn square<T>(table: &[Vec<T>]) -> bool {
    table.len() == TABLE && table.iter().all(|row| row.len() == TABLE)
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
        let (soil_colors, rock_colors) = (planet.soil_colors.mip0, planet.rock_colors.mip0);
        let whole = square(&planet.brush_table) && square(&planet.object_table);
        if !whole || !square(&soil_colors) || !square(&rock_colors) {
            return None;
        }
        let general = planet.general;
        let influence = &general.influence;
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
            influence: [influence.humidity / 255.0, influence.temperature / 255.0],
            brushes,
            choices,
            object_presets: general.object_presets,
            coasts,
            coast_heights: [general.coast_from, general.coast_to],
            brush_table: planet.brush_table,
            object_table: planet.object_table,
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
        let [from, to] = self.coast_heights;
        from < height && height < to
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

    fn at(&self, climate: Climate) -> GroundType<'_> {
        let [humidity, temperature] = climate.map(texel);
        let [brush, object] = self.kind(climate);
        let color = |table: &[Vec<[u8; 4]>]| {
            let [r, g, b, _gloss] = table[temperature][humidity];
            [r, g, b]
        };
        GroundType {
            brush: self.brushes.get(brush).map(String::as_str),
            objects: self.preset(object).copied(),
            color: color(&self.soil_colors),
            rock_color: color(&self.rock_colors),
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
    /// known here. The kinds change from one
    /// texel to the next, a few metres; near a border a point can fall on
    /// the other side.
    pub fn ground_type(&self, position: [f64; 3]) -> Option<GroundType<'_>> {
        let cover = self.cover.as_ref()?;
        let dir = unit(position);
        let uv = map_coordinates(dir);
        let local = self.mix(dir, uv, |tile, at| {
            tile.climate.as_ref().map_or([127.5; 2], |c| c.nearest(at))
        });
        Some(cover.at(cover.moved(cover.climate.sample(uv), local)))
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
