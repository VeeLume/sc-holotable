//! The cells the client strews things on a body by.

use crate::Surface;
use crate::pattern::PatternPoint;
use crate::vector::{Vector, cross, dot, length, sub, unit};

/// Side of a cell in the middle of a cube face, m.
pub(crate) const CELL: f64 = 600.0;
/// One step of the point pattern, m.
const STEP: f64 = 4.5;

/// A cell of a face of the cube around the body.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Cell {
    /// Axis the face is on, and whether on its negative side.
    axis: usize,
    negative: bool,
    x: i32,
    y: i32,
}

/// Where a cell lies: a plane on the ground at its middle.
pub(crate) struct Plane {
    /// The ground at the middle of the cell.
    pub(crate) ground: Vector,
    x_axis: Vector,
    y_axis: Vector,
    /// Along both axes, m.
    pub(crate) size: [f64; 2],
}

impl Plane {
    /// A point of the pattern from the middle, m; `None` when the cell is too
    /// small for it.
    pub(crate) fn offset(&self, point: &PatternPoint) -> Option<[f64; 2]> {
        let at = [point.x, point.y].map(|c| f64::from(c) * STEP);
        let inside = at[0] <= self.size[0] && at[1] <= self.size[1];
        inside.then(|| std::array::from_fn(|i| at[i] - self.size[i] / 2.0))
    }

    pub(crate) fn at(&self, [x, y]: [f64; 2]) -> Vector {
        std::array::from_fn(|i| self.ground[i] + self.x_axis[i] * x + self.y_axis[i] * y)
    }
}

/// The other two axes, in order.
pub(crate) fn plane_axes(axis: usize) -> [usize; 2] {
    match axis {
        0 => [1, 2],
        1 => [0, 2],
        _ => [0, 1],
    }
}

/// The faces of the cube with something within `reach`, a share of the radius,
/// of a direction: the axis and sign of each, and the stretch of its other two
/// axes, -1 to 1.
pub(crate) fn faces_near(
    dir: Vector,
    reach: f64,
) -> impl Iterator<Item = (usize, bool, [[f64; 2]; 2])> {
    let faces = (0..3).flat_map(|a| [(a, false), (a, true)]);
    faces.filter_map(move |(axis, negative)| {
        // On a face this is 1 in the middle and 0.58 at a corner.
        let toward = if negative { -dir[axis] } else { dir[axis] };
        if reach > 0.1 {
            return Some((axis, negative, [[-1.0, 1.0]; 2]));
        }
        let stretch = plane_axes(axis).map(|a| {
            let middle = dir[a] / toward;
            // Things get smaller towards the edge of the face.
            let half = reach / (toward - reach).powi(2);
            [middle - half, middle + half]
        });
        (toward >= 0.45).then_some((axis, negative, stretch))
    })
}

impl Surface {
    /// Every cell whose middle is within `distance` and one cell more.
    pub(crate) fn cells_around(&self, position: Vector, distance: f64) -> Vec<Cell> {
        let reach = (distance + CELL) / self.radius;
        let dir = unit(position);
        let last = (self.radius / CELL) as i32;
        let columns = |[from, to]: [f64; 2]| {
            let [from, to] = [from, to].map(|c| (c * self.radius / CELL) as i32);
            (from - 1).max(-last)..=(to + 1).min(last)
        };
        let mut out = Vec::new();
        for (axis, negative, [across, along]) in faces_near(dir, reach) {
            for x in columns(across) {
                for y in columns(along) {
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

    pub(crate) fn plane(&self, cell: Cell) -> Plane {
        let middle = self.on_cube(cell, 0, 0);
        let side = |dx, dy| sub(self.on_cube(cell, dx, dy), middle).map(|c| c * self.radius);
        let (east, north) = (side(1, 0), side(0, 1));
        let along = dot(east, middle);
        let x_axis = unit(std::array::from_fn(|i| east[i] - middle[i] * along));
        Plane {
            ground: self.ground(middle),
            x_axis,
            y_axis: cross(middle, x_axis),
            size: [length(east), length(north)],
        }
    }

    /// What the client seeds the rolls at a point with: the cell, the place
    /// in the repeating terrain tiles, and the point's own number.
    pub(crate) fn point_seed(&self, cell: Cell, position: Vector, number: u32) -> u32 {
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
pub(crate) fn hash(x: u32) -> u32 {
    let shift = |x: u32, by: u32| (x as i32 >> by) as u32;
    let x = x.wrapping_add(!(x << 15));
    let x = x ^ shift(x, 10);
    let x = x.wrapping_mul(9);
    let x = x ^ shift(x, 6);
    let x = x.wrapping_add(!(x << 11));
    x ^ shift(x, 16)
}
