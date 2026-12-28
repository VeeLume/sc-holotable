//! One body's terrain.

use sc_extract::{AssetSource, Error, Guid, Material, RecordCollection, Result};
use sc_locations::Body;
use tracing::info;

use crate::Ecosystems;
use crate::climate::ClimateMap;
use crate::cover::Cover;
use crate::map::{Edge, GrowthMap, Map};
use crate::planet::Planet;
use crate::site::{GroundBox, Sites};
use crate::trig::map_coordinates;
use crate::vector::{Vector, unit};

/// Texture slot of the body's climate map in a terrain material.
const CLIMATE_SLOT: &str = "TexSlot4";
/// Texture slot of the global height map.
const HEIGHT_SLOT: &str = "TexSlot8";
/// The planet format whose ground types and ore are known.
const V4: &str = "eV4";
/// The tiling around the poles is this much finer where tiles shift in 2D.
const POLAR_SCALE: f64 = 1.11;

/// The sea of a planet or moon.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sea {
    /// Of its surface over [`Surface::radius`], m: the sea is wherever the
    /// ground is lower.
    pub height: f64,
    /// It is ice.
    pub frozen: bool,
}

/// The ground of one planet or moon.
///
/// Holds the body's maps, up to about 140 MB, and 35 MB more with ground
/// types; dropping it frees them. A query
/// reads no files and costs microseconds, so asking for many points is a
/// loop, on as many threads as wanted.
pub struct Surface {
    body: Guid,
    pub(crate) radius: f64,
    scale: f64,
    zero: f64,
    /// Strength of the local relief, m.
    relief: f64,
    /// Tiles between the poles.
    tiles: f64,
    polar_tiles: f64,
    global: Map,
    size: [usize; 2],
    /// Index into `ecosystems`, per cell.
    cells: Vec<u8>,
    /// Tile shift per cell, in tiles.
    shifts: Vec<[f32; 2]>,
    ecosystems: Vec<Option<Tile>>,
    pub(crate) sea: Option<Sea>,
    /// How steep the ground is where bare rock begins.
    pub(crate) rock_slope: f64,
    /// In the planet format whose ground types and ore are known.
    pub(crate) v4: bool,
    /// Only when asked for, and `v4`.
    pub(crate) cover: Option<Cover>,
    pub(crate) sites: Sites,
}

/// The maps of one ecosystem, repeating.
pub(crate) struct Tile {
    relief: Map,
    pub(crate) climate: Option<ClimateMap>,
    pub(crate) growth: Option<GrowthMap>,
}

/// Where a point lies in the repeating tiles, before a cell's own shift.
struct Tiling {
    flat: [f64; 2],
    polar: [f64; 2],
    /// Share of the polar tiling, 0..1.
    pole: f64,
}

impl Surface {
    /// Read the terrain of `body`: heights and ore points.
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
        Self::read_maps(assets, ecosystems, body, false)
    }

    /// [`read`](Self::read) with what [`ground_type`](Self::ground_type) and
    /// [`objects`](Self::objects) need.
    pub fn read_with_ground_types(
        assets: &AssetSource,
        ecosystems: &Ecosystems,
        body: &Body,
    ) -> Result<Option<Self>> {
        Self::read_maps(assets, ecosystems, body, true)
    }

    fn read_maps(
        assets: &AssetSource,
        ecosystems: &Ecosystems,
        body: &Body,
        ground_types: bool,
    ) -> Result<Option<Self>> {
        let Some(planet) = Planet::read(assets, body)? else {
            return Ok(None);
        };
        let sphere = &planet.general.sphere;
        if sphere.gas_giant || sphere.hemispheres {
            return Ok(None);
        }
        let v4 = planet.general.format == V4;
        let ground_types = ground_types && v4;
        let bad = |why: String| Error::Planet(format!("{}: {why}", body.container));

        let material = terrain_material(assets, &planet)?;
        let slot = |slot| texture(&material, slot, body);
        let global = Map::read(assets, slot(HEIGHT_SLOT)?)?;

        let [w, h] = planet.cells;
        let cells = pattern_cells(&planet);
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
        let read = |index: usize| -> Result<Tile> {
            let guid = (planet.general.ecosystems.get(index))
                .ok_or_else(|| bad(format!("no ecosystem {index}")))?;
            let ecosystem = (ecosystems.get(guid))
                .ok_or_else(|| bad(format!("ecosystem {guid} is not known")))?;
            Ok(Tile {
                relief: Map::read(assets, &ecosystem.elevation)?,
                climate: ground_types
                    .then(|| ClimateMap::read(assets, &ecosystem.climate))
                    .transpose()?,
                growth: ground_types
                    .then(|| GrowthMap::read(assets, &ecosystem.growth))
                    .transpose()?,
            })
        };
        let tiles_read = std::thread::scope(|scope| {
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
        let mut out = Self {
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
            ecosystems: tiles_read,
            sea: planet.ocean.general.enabled.then_some(Sea {
                height: planet.ocean.geometry.height,
                frozen: planet.ocean.general.frozen,
            }),
            rock_slope: sphere.rock_slope,
            v4,
            cover: None,
            sites: Sites::read(assets, body, &planet)?,
        };
        if ground_types {
            let climate = ClimateMap::read(assets, slot(CLIMATE_SLOT)?)?;
            let cover = Cover::new(planet, climate);
            out.cover = Some(cover.ok_or_else(|| bad("its tables are not 128 square".into()))?);
        }
        info!(body = body.short_id(), "read surface");
        Ok(Some(out))
    }

    /// The body, as its `StarMapObject`.
    pub fn body(&self) -> Guid {
        self.body
    }

    /// The radius heights count from, m.
    pub fn radius(&self) -> f64 {
        self.radius
    }

    /// The body's sea; `None` on a body without one. [`height`](Self::height)
    /// is that of the sea floor there. Rivers are not part of it.
    pub fn sea(&self) -> Option<Sea> {
        self.sea
    }

    /// Height of the ground above [`radius`](Self::radius), m, straight
    /// above or below a position in the body's frame. Only the direction
    /// from the centre counts, so a unit vector does as well; the centre
    /// itself has no height (NaN).
    ///
    /// This is the ground a player walks on, levelled around buildings.
    pub fn height(&self, position: [f64; 3]) -> f64 {
        let dir = unit(position);
        let bare = self.bare_height(dir);
        bare + (self.sites).lift(dir, dir.map(|c| c * (self.radius + bare)))
    }

    /// The same before places level the ground: what the planet's own files
    /// say. The origin of a place on the ground is at this height, and its
    /// parts at that of the levelled ground.
    pub fn bare_height(&self, position: [f64; 3]) -> f64 {
        let dir = unit(position);
        let uv = map_coordinates(dir);
        let global = (self.global.sample(uv, Edge::Clamp) - self.zero) * self.scale;
        let [local] = self.mix(dir, uv, |tile, at| {
            [tile.relief.sample(at, Edge::Repeat) * 2.0 - 1.0]
        });
        global + local * self.relief
    }

    /// The boxes the terrain has a hole in: cave mouths, and ground that is
    /// open for a building below it. [`height`](Self::height) knows nothing of
    /// them; it is that of the terrain there would be.
    pub fn holes(&self) -> impl Iterator<Item = &GroundBox> {
        self.sites.holes()
    }

    /// The point of the ground straight above or below a position, in the
    /// body's frame, m.
    pub fn ground(&self, position: [f64; 3]) -> [f64; 3] {
        let r = self.radius + self.height(position);
        unit(position).map(|c| c * r)
    }

    /// What the ecosystems of the four cells around a point add up to there,
    /// each tiling on with its own shift, by quintic weights.
    pub(crate) fn mix<const N: usize>(
        &self,
        dir: Vector,
        [u, v]: [f64; 2],
        sample: impl Fn(&Tile, [f64; 2]) -> [f64; N],
    ) -> [f64; N] {
        if dir[0].is_nan() {
            return [f64::NAN; N];
        }
        let [w, h] = self.size;
        let (x, y) = (u * w as f64, v * h as f64);
        let smooth = |t: f64| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
        let (fx, fy) = (smooth(x.fract()), smooth(y.fract()));
        let tiling = self.tiling(dir, [u, v]);
        let mut sum = [0.0; N];
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let weight =
                (if dx == 1 { fx } else { 1.0 - fx }) * (if dy == 1 { fy } else { 1.0 - fy });
            let cell = (y as usize + dy).min(h - 1) * w + (x as usize + dx) % w;
            let Some(tile) = &self.ecosystems[usize::from(self.cells[cell])] else {
                continue;
            };
            let shift = self.shifts[cell].map(f64::from);
            let shares = [
                (tiling.flat, 1.0 - tiling.pole),
                (tiling.polar, tiling.pole),
            ];
            for (at, share) in shares {
                if share > 0.0 {
                    let part = sample(tile, [at[0] + shift[0], at[1] + shift[1]]);
                    for (sum, part) in sum.iter_mut().zip(part) {
                        *sum += part * weight * share;
                    }
                }
            }
        }
        sum
    }

    /// Two tiles around the body for each from pole to pole. Away from the
    /// equator that fades into a tiling of the hemisphere's stereographic
    /// plane.
    fn tiling(&self, dir: Vector, [u, v]: [f64; 2]) -> Tiling {
        let plane = |c: f64| (c / (1.0 + dir[2].abs()) * 0.5 + 0.5) * self.polar_tiles;
        Tiling {
            flat: [u * 2.0 * self.tiles, v * self.tiles],
            polar: [plane(dir[0]), plane(dir[1])],
            pole: (dir[2] * dir[2] * 10.0 - 1.5).clamp(0.0, 1.0),
        }
    }

    /// The point in the repeating tiles as the client seeds things with it:
    /// in cells of the body's grid, never wrapped, and without the polar
    /// tiling.
    pub(crate) fn tile_texel(&self, position: Vector) -> [u32; 2] {
        let dir = unit(position);
        let [u, v] = map_coordinates(dir);
        let [w, h] = self.size;
        let (x, y) = ((u * w as f64) as usize % w, (v * h as f64) as usize);
        let shift = self.shifts[y.min(h - 1) * w + x].map(f64::from);
        let flat = self.tiling(dir, [u, v]).flat;
        [
            ((flat[0] + shift[0]) * w as f64) as u32,
            ((flat[1] + shift[1]) * h as f64) as u32,
        ]
    }
}

/// The material that names a body's maps.
fn terrain_material(assets: &AssetSource, planet: &Planet) -> Result<Material> {
    let stem = planet.general.sphere.material.trim_end_matches(".mtl");
    Material::read(assets, &format!("{stem}.mtl"))
}

fn texture<'a>(material: &'a Material, slot: &str, body: &Body) -> Result<&'a str> {
    (material.submaterials.iter())
        .find_map(|m| m.texture(slot))
        .map(|t| t.file.as_str())
        .ok_or_else(|| {
            let why = "its terrain material has no";
            Error::Planet(format!("{}: {why} {slot}", body.container))
        })
}

/// Which of the body's ecosystems each cell is made of, row by row.
fn pattern_cells(planet: &Planet) -> Vec<u8> {
    let [w, h] = planet.cells;
    (planet.splat_map.as_chunks::<4>().0.iter())
        .take(w * h)
        .map(|c| c[2] >> 4)
        .collect()
}

/// The lowest ground of a body over its radius, m, as the client reckons it:
/// every cell's lowest texel of the body's own map plus the lowest relief of
/// the cell's ecosystem. Nothing need be that low, as the two rarely meet.
/// `None` where the ground is not a height map.
pub(crate) fn lowest_ground(
    assets: &AssetSource,
    ecosystems: &Ecosystems,
    body: &Body,
    planet: &Planet,
) -> Result<Option<f64>> {
    let sphere = &planet.general.sphere;
    if sphere.gas_giant || sphere.hemispheres {
        return Ok(None);
    }
    let material = terrain_material(assets, planet)?;
    let global = Map::read(assets, texture(&material, HEIGHT_SLOT, body)?)?;
    let mut relief = [0.0; 16];
    for (relief, guid) in relief.iter_mut().zip(&planet.general.ecosystems) {
        if let Some(ecosystem) = ecosystems.get(guid) {
            *relief = ecosystem.lowest;
        }
    }
    let lowest = (global.lowest_by_cell(planet.cells))
        .zip(pattern_cells(planet))
        .map(|(texel, pattern)| (texel - sphere.zero) * sphere.scale + relief[usize::from(pattern)])
        .min_by(f64::total_cmp);
    Ok(lowest)
}
