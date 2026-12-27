//! What kind of ground lies where.

use sc_extract::Guid;

use crate::Surface;
use crate::climate::{Climate, ClimateMap};
use crate::planet::Planet;
use crate::trig::map_coordinates;
use crate::vector::unit;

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
}

/// A body's climate and what ground it makes.
pub(crate) struct Cover {
    climate: ClimateMap,
    /// Share of the ecosystems' climate, humidity and temperature.
    influence: [f64; 2],
    brushes: Vec<String>,
    object_presets: Vec<Guid>,
    /// Both by temperature, then humidity.
    brush_table: Vec<Vec<u8>>,
    object_table: Vec<Vec<u8>>,
}

impl Cover {
    /// `None` when the document's tables do not have the size the client
    /// reads.
    pub(crate) fn new(planet: Planet, climate: ClimateMap) -> Option<Self> {
        let square = |t: &[Vec<u8>]| t.len() == TABLE && t.iter().all(|row| row.len() == TABLE);
        if !square(&planet.brush_table) || !square(&planet.object_table) {
            return None;
        }
        let influence = &planet.general.influence;
        Some(Self {
            climate,
            influence: [influence.humidity / 255.0, influence.temperature / 255.0],
            brushes: planet.general.brushes.into_iter().map(|b| b.name).collect(),
            object_presets: planet.general.object_presets,
            brush_table: planet.brush_table,
            object_table: planet.object_table,
        })
    }

    fn at(&self, climate: Climate) -> GroundType<'_> {
        let [humidity, temperature] =
            climate.map(|c| ((c * 257.0 + 0.499) as usize >> 9).min(TABLE - 1));
        let index = |table: &[Vec<u8>]| usize::from(table[temperature][humidity]);
        let objects = self.object_presets.get(index(&self.object_table));
        GroundType {
            brush: (self.brushes.get(index(&self.brush_table))).map(String::as_str),
            objects: objects.copied().filter(|guid| !guid.is_empty()),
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
        let global = cover.climate.sample(uv);
        let local = self.mix(dir, uv, |tile, at| {
            tile.climate.as_ref().map_or([127.5; 2], |c| c.nearest(at))
        });
        Some(cover.at([0, 1].map(|c| {
            let moved = global[c] + (local[c] - 127.5) * cover.influence[c];
            moved.clamp(0.0, 255.0)
        })))
    }
}
