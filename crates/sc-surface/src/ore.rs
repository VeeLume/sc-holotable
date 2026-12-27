//! The points of a body that can carry a deposit.

use crate::Surface;
use crate::pattern::{PatternPoint, pattern};
use crate::vector::{Vector, cross, dot, length, sub, unit};

/// Side of a cell in the middle of a cube face, m.
const CELL: f64 = 600.0;
/// One step of the point pattern, m.
const STEP: f64 = 4.5;

/// The one point of a terrain cell that can carry a deposit.
///
/// The client splits a body into cells of about 600 m and rolls once per
/// cell whether a deposit is there, which depends on the shard. Where it
/// would be does not: that is this point. Its rocks stand around it, vehicle
/// rocks within about 10 m, ship rocks within about 200 m.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrePoint {
    /// On the ground, in the body's frame, m.
    pub position: [f64; 3],
    /// What the client seeds the point's rolls with; `sc_mining::RockSeed`
    /// takes it as `point`.
    pub seed: u32,
    /// Width times depth of the cell, m², as the client takes its area: up to
    /// a sixth too much where cells are slanted, near the corners of the cube
    /// they are laid out on. The odds of a deposit grow with it.
    pub cell_area: f64,
}

/// A cell of a face of the cube around the body.
#[derive(Debug, Clone, Copy)]
struct Cell {
    /// Axis the face is on, and whether on its negative side.
    axis: usize,
    negative: bool,
    x: i32,
    y: i32,
}

/// The other two axes, in order.
fn plane_axes(axis: usize) -> [usize; 2] {
    match axis {
        0 => [1, 2],
        1 => [0, 2],
        _ => [0, 1],
    }
}

impl Surface {
    /// The ore points within `distance` metres of a position, measured from
    /// the ground below it. In no order. Costs up to 100 µs per cell, so ask
    /// for tens of kilometres, not for a whole body.
    ///
    /// `None` on Nyx I, whose newer planet format places ore by another
    /// rule, which is not known here.
    ///
    /// Checked on Pyro II, where all four deposits visited lay at such a
    /// point. No other body has been checked in the game.
    pub fn ore_points(
        &self,
        position: [f64; 3],
        distance: f64,
    ) -> Option<impl Iterator<Item = OrePoint> + '_> {
        if !self.v4 {
            return None;
        }
        let from = self.ground(position);
        let cells = self.cells_around(position, distance);
        Some((cells.into_iter()).filter_map(move |cell| {
            let point = self.ore_point(cell)?;
            (length(sub(point.position, from)) <= distance).then_some(point)
        }))
    }

    /// Every cell whose ore point can be within `distance`.
    fn cells_around(&self, position: Vector, distance: f64) -> Vec<Cell> {
        // The point is near the middle of its cell, not on it.
        let reach = (distance + CELL) / self.radius;
        let dir = unit(position);
        let last = (self.radius / CELL) as i32;
        let mut out = Vec::new();
        for (axis, negative) in (0..3).flat_map(|a| [(a, false), (a, true)]) {
            // On a face this is 1 in the middle and 0.58 at a corner.
            let toward = if negative { -dir[axis] } else { dir[axis] };
            let columns = |a: usize| {
                if reach > 0.1 {
                    return -last..=last;
                }
                let middle = dir[a] / toward * self.radius / CELL;
                // Cells get smaller towards the edge of the face.
                let half = reach * self.radius / CELL / (toward - reach).powi(2);
                ((middle - half) as i32 - 1).max(-last)..=((middle + half) as i32 + 1).min(last)
            };
            if reach <= 0.1 && toward < 0.45 {
                continue;
            }
            let [a, b] = plane_axes(axis);
            for x in columns(a) {
                for y in columns(b) {
                    let cell = Cell {
                        axis,
                        negative,
                        x,
                        y,
                    };
                    if length(sub(self.on_cube(cell, 0, 0), dir)) <= reach {
                        out.push(cell);
                    }
                }
            }
        }
        out
    }

    /// Direction of the middle of the cell `dx`, `dy` cells on.
    fn on_cube(&self, cell: Cell, dx: i32, dy: i32) -> Vector {
        let [a, b] = plane_axes(cell.axis);
        let mut p = [0.0; 3];
        p[a] = f64::from(cell.x + dx) * CELL;
        p[b] = f64::from(cell.y + dy) * CELL;
        p[cell.axis] = if cell.negative {
            -self.radius
        } else {
            self.radius
        };
        unit(p)
    }

    /// The pattern point nearest to the middle of the cell on the ground.
    fn ore_point(&self, cell: Cell) -> Option<OrePoint> {
        let middle = self.on_cube(cell, 0, 0);
        let side = |dx, dy| sub(self.on_cube(cell, dx, dy), middle).map(|c| c * self.radius);
        let (east, north) = (side(1, 0), side(0, 1));
        let (width, depth) = (length(east), length(north));
        let along = dot(east, middle);
        let x_axis = unit(std::array::from_fn(|i| east[i] - middle[i] * along));
        let y_axis = cross(middle, x_axis);
        let ground = self.ground(middle);

        // Nearest first by the distance on the plane, which is never more
        // than the real one but for the curve of the ground.
        let mut near: Vec<(f64, [f64; 2], &PatternPoint)> = (pattern().iter())
            .filter_map(|p| {
                let (x, y) = (f64::from(p.x) * STEP, f64::from(p.y) * STEP);
                let offset = [x - width / 2.0, y - depth / 2.0];
                let away = offset[0].hypot(offset[1]);
                (x <= width && y <= depth).then_some((away, offset, p))
            })
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut best: Option<(f64, Vector, &PatternPoint)> = None;
        for (away, [x, y], point) in near {
            if best.is_some_and(|(nearest, ..)| away * 0.98 > nearest) {
                break;
            }
            let position = self.ground(std::array::from_fn(|i| {
                ground[i] + x_axis[i] * x + y_axis[i] * y
            }));
            let away = length(sub(position, ground));
            if best.is_none_or(|(nearest, ..)| away < nearest) {
                best = Some((away, position, point));
            }
        }
        let (_, position, point) = best?;
        Some(OrePoint {
            position,
            seed: self.point_seed(cell, position, point.number),
            cell_area: width * depth,
        })
    }

    /// The cell, the place in the repeating terrain tiles, and the point's
    /// own number.
    fn point_seed(&self, cell: Cell, position: Vector, number: u32) -> u32 {
        let [a, b] = self.tile_texel(position);
        let cell = hash(hash((cell.x as u32).wrapping_mul(2000)).wrapping_add(hash(cell.y as u32)));
        hash(
            cell.wrapping_add(hash(a))
                .wrapping_add(hash(b))
                .wrapping_add(number),
        )
    }
}

/// Thomas Wang's 32-bit integer hash, with arithmetic shifts.
fn hash(x: u32) -> u32 {
    let shift = |x: u32, by: u32| (x as i32 >> by) as u32;
    let x = x.wrapping_add(!(x << 15));
    let x = x ^ shift(x, 10);
    let x = x.wrapping_mul(9);
    let x = x ^ shift(x, 6);
    let x = x.wrapping_add(!(x << 11));
    x ^ shift(x, 16)
}
