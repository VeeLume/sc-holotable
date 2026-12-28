//! Grass, pebbles and other small things on a body.

use sc_extract::RecordCollection;

use crate::Surface;
use crate::cell::{faces_near, hash, plane_axes};
use crate::cover::{Cover, Growing};
use crate::object_preset::{GroundCoverRecipe, ObjectGroup, ObjectPreset, ObjectPresets};
use crate::scatter::{is_rock, random, upright};
use crate::site::around;
use crate::vector::{Vector, cross, dot, length, sub, unit};

/// Most side of a patch in the middle of a cube face, m. The client skips
/// larger ones; no body with terrain has them.
const MOST: f32 = 500.0;
/// Least distance of two points there, and what the client measures the slope
/// and the evenness of the ground over, m.
const STEP: f32 = 3.753_846_2;

/// A tuft of grass, a pebble or another small thing on the ground of a body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroundCover<'a> {
    /// What it is.
    pub recipe: &'a GroundCoverRecipe,
    /// Of the model's origin, in the body's frame, m.
    /// Seaweed and the like float on the [sea](Surface::sea).
    pub position: [f64; 3],
    /// The model's X, Y and Z axes in the body's frame, of length 1.
    pub axes: [[f64; 3]; 3],
    /// Size as a multiple of the model's.
    pub scale: f64,
}

/// How a body is cut into patches, the same on every face of its cube.
#[derive(Debug, Clone, Copy)]
struct Grid {
    radius: f64,
    /// Side of a patch in the middle of a face, m.
    size: f32,
    /// Patches from the middle of a face to its edge.
    half: i32,
    /// Points along a side.
    points: u32,
}

/// A patch of a face of the cube around the body.
#[derive(Debug, Clone, Copy)]
struct Patch {
    /// Axis the face is on, and whether on its negative side.
    axis: usize,
    negative: bool,
    x: i32,
    y: i32,
}

/// A point of a patch, and what lies there but for the ground's shape.
struct Point {
    seed: u32,
    /// The ground.
    position: Vector,
    up: Vector,
    /// Of the ground over [`Surface::radius`], m.
    height: f64,
    /// Along the patch's sides.
    sides: [Vector; 2],
    growing: Growing,
}

impl Grid {
    /// `None` where nothing grows.
    fn new(radius: f64, level: i32) -> Option<Self> {
        let size = 2.0 * radius as f32 / (level as f32).exp2();
        ((1..=30).contains(&level) && size <= MOST).then(|| Self {
            radius,
            size,
            half: 1 << (level - 1),
            points: (size / STEP) as u32,
        })
    }

    /// The direction of a place in a patch, from 0 to 1 along its sides.
    fn direction(&self, patch: Patch, at: [f32; 2]) -> Vector {
        let size = f64::from(self.size);
        // Through an f32, which moves a point by up to 3 cm.
        let along = |number: i32, at: f32| {
            let middle = size * (f64::from(number) + 0.5);
            f64::from((middle - size / 2.0 + f64::from(self.size * at)) as f32)
        };
        let mut p = [0.0; 3];
        let [a, b] = plane_axes(patch.axis);
        p[a] = along(patch.x, at[0]);
        p[b] = along(patch.y, at[1]);
        p[patch.axis] = if patch.negative {
            -self.radius
        } else {
            self.radius
        };
        unit(p)
    }

    /// The directions of a patch's sides.
    fn sides(&self, patch: Patch) -> [Vector; 2] {
        let [corner, right, top] =
            [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]].map(|at| self.direction(patch, at));
        let x = unit(sub(right, corner));
        let up = unit(cross(x, sub(top, corner)));
        [x, cross(up, x)]
    }

    /// The patches with something within `distance` metres of a direction.
    fn around(self, dir: Vector, distance: f64) -> impl Iterator<Item = Patch> {
        let across = f64::from(self.size);
        let reach = (distance + across) / self.radius;
        let numbers = move |stretch: [f64; 2]| {
            let [from, to] = stretch.map(|c| (c * self.radius / across).floor() as i32);
            from.max(-self.half)..=to.min(self.half - 1)
        };
        faces_near(dir, reach).flat_map(move |(axis, negative, [across, along])| {
            let row = move |x| {
                numbers(along).map(move |y| Patch {
                    axis,
                    negative,
                    x,
                    y,
                })
            };
            let near =
                move |patch: &Patch| length(sub(self.direction(*patch, [0.5; 2]), dir)) <= reach;
            numbers(across).flat_map(row).filter(near)
        })
    }
}

impl Surface {
    /// The grass, pebbles and other small things within `distance` metres of a
    /// position, measured from the ground below it. In no order.
    ///
    /// They are many, so ask for what is near the camera: within 100 m there
    /// are several thousand on most bodies and up to 50,000 in the thickest
    /// places, which takes some 30 ms.
    ///
    /// `None` when the surface was not read
    /// [with ground types](Self::read_with_ground_types), and on Nyx I, whose
    /// newer planet format has another rule, which is not known here.
    ///
    /// What rivers add on their banks is not part of it. The game leaves the
    /// ground free at some buildings, and so does this.
    pub fn ground_cover<'a>(
        &'a self,
        presets: &'a ObjectPresets,
        position: [f64; 3],
        distance: f64,
    ) -> Option<impl Iterator<Item = GroundCover<'a>> + 'a> {
        let cover = self.cover.as_ref()?;
        let from = self.ground(position);
        // Things stand up to so far from their point.
        let spread = (cover.presets(presets))
            .flat_map(|preset| &preset.groups)
            .flat_map(|group| &group.ground_cover)
            .fold(0.0f64, |far, thing| far.max(thing.offset.abs()))
            * std::f64::consts::SQRT_2;
        let reach = distance + spread;
        let dir = unit(from);
        let patches = Grid::new(self.radius, cover.patch_level)
            .into_iter()
            .flat_map(move |grid| grid.around(dir, reach).map(move |patch| (grid, patch)));
        Some(patches.flat_map(move |(grid, patch)| {
            let mut out = Vec::new();
            let sides = grid.sides(patch);
            let own = hash((grid.size as u32).wrapping_add((patch.x as u32).wrapping_mul(2)));
            for number in 0..grid.points * grid.points {
                let at = [number % grid.points, number / grid.points]
                    .map(|n| (n as f32 + 0.5) / grid.points as f32);
                let up = grid.direction(patch, at);
                if length(sub(up, dir)) * self.radius <= reach {
                    let seed = hash(own.wrapping_add(number));
                    self.cover_at(cover, presets, (up, sides), seed, &mut out);
                }
            }
            out.retain(|o: &GroundCover<'_>| length(sub(o.position, from)) <= distance);
            out
        }))
    }

    /// The things of one point.
    fn cover_at<'a>(
        &'a self,
        cover: &Cover,
        presets: &'a ObjectPresets,
        (up, sides): (Vector, [Vector; 2]),
        seed: u32,
        out: &mut Vec<GroundCover<'a>>,
    ) {
        let growing = self.growing(cover, up);
        let find = |guid| presets.get(guid);
        let own = cover.pick(growing.kind, seed).0.and_then(find);
        let coast = (self.sea.and(cover.coast(growing.kind[0]))).and_then(find);
        let grows = |preset: Option<&ObjectPreset>| {
            preset.is_some_and(|p| p.groups.iter().any(|g| !g.ground_cover.is_empty()))
        };
        if !grows(own) && !grows(coast) {
            return;
        }
        let height = self.height(up);
        let (own, added) = if coast.is_some() && cover.by_the_sea(height) {
            (coast, None)
        } else {
            (own, coast.filter(|_| cover.on_coast(height)))
        };
        let point = Point {
            seed,
            position: up.map(|c| c * (self.radius + height)),
            up,
            height,
            sides,
            growing,
        };
        if !self.sites.is_bare(point.position) {
            self.grow(own, added, &point, out);
        }
    }

    /// Put the one group that grows at a point around it.
    fn grow<'a>(
        &self,
        own: Option<&'a ObjectPreset>,
        added: Option<&'a ObjectPreset>,
        point: &Point,
        out: &mut Vec<GroundCover<'a>>,
    ) {
        let groups = |p: Option<&'a ObjectPreset>| p.map_or(&[][..], |p| p.groups.as_slice());
        let (own, added) = (groups(own), groups(added));
        let count = (own.len() + added.len()) as u32;
        // One roll for all groups, where large things have one each.
        let roll = (next(point.seed.into()) >> 16) as u32;
        let percent = f64::from(roll) / 4_294_967_296.0 * 100.0;
        let mut candidates = (0..count)
            .map(|k| {
                let at = (point.seed.wrapping_add(k) % count) as usize;
                own.get(at).unwrap_or_else(|| &added[at - own.len()])
            })
            .filter(|group| {
                let [low, high] = group.heights;
                let high_enough = self.sea.is_none() || (low..=high).contains(&point.height);
                !group.ground_cover.is_empty()
                    && group.chance > percent
                    && high_enough
                    && point.growing.within(group.growth)
            })
            .peekable();
        if candidates.peek().is_none() {
            return;
        }
        let normal = self.normal(point.up, point.position, f64::from(STEP));
        let slope = 1.0 - dot(normal, point.up);
        let on_slope = |[least, most]: [f64; 2]| least <= slope && slope <= most;
        let Some(group) = candidates.find(|group| on_slope(group.cover_slope)) else {
            return;
        };
        let humidity = point.growing.humidity;
        if is_rock(slope, group.rock_offset, self.rock_slope, humidity) != group.on_rock {
            return;
        }
        if group.cover_on_sea && self.sea.is_none_or(|sea| point.height > sea.height) {
            return;
        }
        let unevenness = self.unevenness(point, normal);
        let mut state = u64::from(point.seed);
        let kinds = group.ground_cover.len() as u32;
        for k in 0..kinds {
            let recipe = &group.ground_cover[(roll.wrapping_add(k) % kinds) as usize];
            if unevenness > recipe.unevenness {
                continue;
            }
            for _ in 0..recipe.count {
                state = next(state);
                out.push(self.grow_one(group, recipe, point, normal, (state >> 16) as u32));
            }
        }
    }

    /// How far the ground around a point is off the plane through it, m.
    fn unevenness(&self, point: &Point, normal: Vector) -> f64 {
        let step = f64::from(STEP);
        (point.sides.iter())
            .flat_map(|side| [side.map(|c| c * step), side.map(|c| c * -step)])
            .map(|by| {
                let there = self.ground(std::array::from_fn(|i| point.position[i] + by[i]));
                dot(sub(there, point.position), normal).abs()
            })
            .fold(0.0, f64::max)
    }

    fn grow_one<'a>(
        &self,
        group: &ObjectGroup,
        recipe: &'a GroundCoverRecipe,
        point: &Point,
        normal: Vector,
        roll: u32,
    ) -> GroundCover<'a> {
        let angle = random(roll) * std::f64::consts::TAU;
        let beside = around(normal);
        let axes = if recipe.leans && !group.cover_on_sea {
            let (sin, cos) = angle.sin_cos();
            let across = cross(normal, beside[0]);
            let x = std::array::from_fn(|i| beside[0][i] * cos + across[i] * sin);
            [x, cross(normal, x), normal]
        } else {
            upright(point.up, angle)
        };
        let [x, y] =
            [roll, roll.wrapping_add(3)].map(|at| (random(at) * 2.0 - 1.0) * recipe.offset);
        let place: Vector =
            std::array::from_fn(|i| point.position[i] + beside[0][i] * x + beside[1][i] * y);
        let ground = self.ground(place);
        let mut position = std::array::from_fn(|i| ground[i] + axes[2][i] * recipe.raise);
        if let Some(sea) = self.sea.filter(|_| group.cover_on_sea) {
            position = unit(position).map(|c| c * (self.radius + sea.height));
        }
        let [least, most] = recipe.scale;
        GroundCover {
            recipe,
            position,
            axes,
            scale: (least + (most - least) * random(roll)).min(most).max(least),
        }
    }
}

/// The client's random numbers: the state after this one.
fn next(state: u64) -> u64 {
    state.wrapping_mul(0x343FD).wrapping_add(0x26_9EC3)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RADIUS: f64 = 340_830.0;

    fn grid() -> Grid {
        Grid::new(RADIUS, 11).unwrap()
    }

    #[test]
    fn patches_are_a_power_of_two_across_a_face() {
        let across = f64::from(grid().size) * f64::from(grid().half);
        assert!((across - RADIUS).abs() < 0.1);
    }

    #[test]
    fn nothing_grows_in_patches_over_500_metres() {
        assert!(Grid::new(800_000.0, 10).is_none());
        assert!(Grid::new(213_000.0, 10).is_some());
    }

    #[test]
    fn neighbouring_patches_share_a_side() {
        let grid = grid();
        for (axis, negative) in [(0, false), (1, true), (2, false)] {
            let patch = |x| Patch {
                axis,
                negative,
                x,
                y: -1000,
            };
            let [right, left] = [
                grid.direction(patch(76), [1.0, 0.25]),
                grid.direction(patch(77), [0.0, 0.25]),
            ];
            assert!(length(sub(right, left)) * RADIUS < 0.05);
        }
    }

    #[test]
    fn every_point_near_a_place_is_in_a_patch_around_it() {
        let grid = grid();
        // Close to the edge of two faces.
        let dir = unit([1.0, -0.9999, 0.3]);
        let found: Vec<Patch> = grid.around(dir, 300.0).collect();
        let holds = |p: Vector| {
            found.iter().any(|patch| {
                let toward = if patch.negative {
                    -p[patch.axis]
                } else {
                    p[patch.axis]
                };
                let at = plane_axes(patch.axis)
                    .map(|a| (p[a] / toward * RADIUS / f64::from(grid.size)).floor() as i32);
                toward > 0.5 && at == [patch.x, patch.y]
            })
        };
        let [east, north] = around(dir);
        for i in 0..64 {
            let (sin, cos) = (f64::from(i) / 64.0 * std::f64::consts::TAU).sin_cos();
            let by = 299.0 / RADIUS;
            let p = unit(std::array::from_fn(|k| {
                dir[k] + (east[k] * cos + north[k] * sin) * by
            }));
            assert!(holds(p), "{i}");
        }
    }
}
