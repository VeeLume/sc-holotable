//! One body's terrain.

use sc_extract::{AssetSource, Error, Guid, Material, RecordCollection, Result};
use sc_locations::Body;
use tracing::info;

use crate::Ecosystems;
use crate::map::{Edge, Map};
use crate::planet::Planet;
use crate::trig::map_coordinates;

/// Texture slot of the global height map in a terrain material.
const HEIGHT_SLOT: &str = "TexSlot8";
/// The tiling around the poles is this much finer where tiles shift in 2D.
const POLAR_SCALE: f64 = 1.11;

/// The ground of one planet or moon.
///
/// Holds the body's maps, up to about 140 MB; dropping it frees them. A query
/// reads no files and costs microseconds, so asking for many points is a
/// loop, on as many threads as wanted.
pub struct Surface {
    body: Guid,
    radius: f64,
    scale: f64,
    zero: f64,
    /// Strength of the local relief, m.
    relief: f64,
    /// Tiles between the poles.
    tiles: f64,
    polar_tiles: f64,
    global: Map,
    size: [usize; 2],
    /// Index into `relief_maps`, per cell.
    cells: Vec<u8>,
    /// Tile shift per cell, in tiles.
    shifts: Vec<[f32; 2]>,
    relief_maps: Vec<Option<Map>>,
}

/// Where a point lies in the cells, and how much each of the four around it
/// counts.
struct Blend {
    cells: [usize; 4],
    weights: [f64; 4],
}

/// Where a point lies in the repeating tiles, before a cell's own shift.
struct Tiling {
    flat: [f64; 2],
    polar: [f64; 2],
    /// Share of the polar tiling, 0..1.
    pole: f64,
}

impl Surface {
    /// Read the terrain of `body`.
    ///
    /// `None` when it has no ground to stand on: gas giants, and ArcCorp,
    /// whose height map is empty under its city. An ecosystem the body uses
    /// but `ecosystems` lacks is an error, since every height near it would
    /// be wrong.
    pub fn read(
        assets: &AssetSource,
        ecosystems: &Ecosystems,
        body: &Body,
    ) -> Result<Option<Self>> {
        let Some(planet) = Planet::read(assets, body)? else {
            return Ok(None);
        };
        let sphere = &planet.general.sphere;
        if sphere.gas_giant || sphere.hemispheres {
            return Ok(None);
        }
        let bad = |why: String| Error::Planet(format!("{}: {why}", body.container));

        let stem = sphere.material.trim_end_matches(".mtl");
        let material = Material::read(assets, &format!("{stem}.mtl"))?;
        let slot = (material.submaterials.iter())
            .find_map(|m| m.texture(HEIGHT_SLOT))
            .ok_or_else(|| bad(format!("{stem}.mtl has no {HEIGHT_SLOT}")))?;
        let global = Map::read(assets, &slot.file)?;

        let [w, h] = planet.cells;
        let cells: Vec<u8> = (planet.splat_map.as_chunks::<4>().0.iter())
            .take(w * h)
            .map(|c| c[2] >> 4)
            .collect();
        let [sw, sh] = planet.shift_cells;
        let shifts = (0..w * h)
            .map(|i| {
                let byte = planet.shifts[(i / w) * sh / h * sw + (i % w) * sw / w];
                if sphere.shifts_2d {
                    [f32::from(byte & 15) / 16.0, f32::from(byte >> 4) / 16.0]
                } else {
                    [f32::from(byte) / 256.0; 2]
                }
            })
            .collect();

        let mut used = [false; 16];
        for &c in &cells {
            used[usize::from(c)] = true;
        }
        let read = |index: usize| -> Result<Map> {
            let guid = (planet.general.ecosystems.get(index))
                .ok_or_else(|| bad(format!("no ecosystem {index}")))?;
            let ecosystem = (ecosystems.get(guid))
                .ok_or_else(|| bad(format!("ecosystem {guid} is not known")))?;
            Map::read(assets, &ecosystem.elevation)
        };
        let relief_maps = std::thread::scope(|scope| {
            let read = &read;
            let jobs: Vec<_> = (0..used.len())
                .map(|i| used[i].then(|| scope.spawn(move || read(i))))
                .collect();
            (jobs.into_iter())
                .map(|job| {
                    job.map(|j| j.join().expect("reading a map does not panic"))
                        .transpose()
                })
                .collect::<Result<Vec<_>>>()
        })?;

        let tiles = h as f64 / sphere.cells_per_tile;
        info!(body = body.short_id(), "read surface");
        Ok(Some(Self {
            body: body.guid,
            radius: sphere.radius,
            scale: sphere.scale,
            zero: sphere.zero,
            relief: sphere.relief * 1000.0,
            tiles,
            polar_tiles: tiles * if sphere.shifts_2d { POLAR_SCALE } else { 1.0 },
            global,
            size: planet.cells,
            cells,
            shifts,
            relief_maps,
        }))
    }

    /// The body, as its `StarMapObject`.
    pub fn body(&self) -> Guid {
        self.body
    }

    /// The radius heights count from, m.
    pub fn radius(&self) -> f64 {
        self.radius
    }

    /// Height of the ground above [`radius`](Self::radius), m, straight
    /// above or below a position in the body's frame. Only the direction
    /// from the centre counts, so a unit vector does as well; the centre
    /// itself has no height (NaN).
    pub fn height(&self, position: [f64; 3]) -> f64 {
        let dir = unit(position);
        let uv = map_coordinates(dir);
        let global = (self.global.sample(uv, Edge::Clamp) - self.zero) * self.scale;
        global + self.local(dir, uv) * self.relief
    }

    /// The point of the ground straight above or below a position, in the
    /// body's frame, m.
    pub fn ground(&self, position: [f64; 3]) -> [f64; 3] {
        let r = self.radius + self.height(position);
        unit(position).map(|c| c * r)
    }

    /// Local relief, -1..1. The ecosystems of the four cells around the
    /// point, each with its own shift.
    fn local(&self, dir: [f64; 3], uv: [f64; 2]) -> f64 {
        if dir[0].is_nan() {
            return f64::NAN;
        }
        let blend = self.blend(uv);
        let tiling = self.tiling(dir, uv);
        (blend.cells.iter().zip(blend.weights))
            .map(|(&cell, weight)| {
                let Some(Some(map)) = self.relief_maps.get(usize::from(self.cells[cell])) else {
                    return 0.0;
                };
                let shift = self.shifts[cell].map(f64::from);
                let sample = |at: [f64; 2]| {
                    map.sample([at[0] + shift[0], at[1] + shift[1]], Edge::Repeat) * 2.0 - 1.0
                };
                let relief = match tiling.pole {
                    0.0 => sample(tiling.flat),
                    1.0 => sample(tiling.polar),
                    pole => sample(tiling.flat) * (1.0 - pole) + sample(tiling.polar) * pole,
                };
                relief * weight
            })
            .sum()
    }

    /// Quintic weights between the cells.
    fn blend(&self, [u, v]: [f64; 2]) -> Blend {
        let [w, h] = self.size;
        let (x, y) = (u * w as f64, v * h as f64);
        let smooth = |t: f64| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
        let (fx, fy) = (smooth(x.fract()), smooth(y.fract()));
        let cell = |dx: usize, dy: usize| (y as usize + dy).min(h - 1) * w + (x as usize + dx) % w;
        Blend {
            cells: [cell(0, 0), cell(1, 0), cell(0, 1), cell(1, 1)],
            weights: [
                (1.0 - fx) * (1.0 - fy),
                fx * (1.0 - fy),
                (1.0 - fx) * fy,
                fx * fy,
            ],
        }
    }

    /// Two tiles around the body for each from pole to pole. Away from the
    /// equator that fades into a tiling of the hemisphere's stereographic
    /// plane.
    fn tiling(&self, dir: [f64; 3], [u, v]: [f64; 2]) -> Tiling {
        let plane = |c: f64| (c / (1.0 + dir[2].abs()) * 0.5 + 0.5) * self.polar_tiles;
        Tiling {
            flat: [u * 2.0 * self.tiles, v * self.tiles],
            polar: [plane(dir[0]), plane(dir[1])],
            pole: (dir[2] * dir[2] * 10.0 - 1.5).clamp(0.0, 1.0),
        }
    }
}

fn unit(p: [f64; 3]) -> [f64; 3] {
    let length = p.iter().map(|c| c * c).sum::<f64>().sqrt();
    p.map(|c| c / length)
}
