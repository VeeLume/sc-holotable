//! The points of a body that can carry a deposit.

use crate::Surface;
use crate::cell::Cell;
use crate::pattern::{PatternPoint, pattern};
use crate::vector::{length, sub};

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

    /// The pattern point nearest to the middle of the cell on the ground.
    fn ore_point(&self, cell: Cell) -> Option<OrePoint> {
        let plane = self.plane(cell);
        // Nearest first by the distance on the plane, which is never more
        // than the real one but for the curve of the ground.
        let mut near: Vec<(f64, [f64; 2], &PatternPoint)> = (pattern().iter())
            .filter_map(|point| {
                let offset = plane.offset(point)?;
                Some((offset[0].hypot(offset[1]), offset, point))
            })
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut best: Option<(f64, [f64; 3], &PatternPoint)> = None;
        for (away, offset, point) in near {
            if best.is_some_and(|(nearest, ..)| away * 0.98 > nearest) {
                break;
            }
            let position = self.ground(plane.at(offset));
            let away = length(sub(position, plane.ground));
            if best.is_none_or(|(nearest, ..)| away < nearest) {
                best = Some((away, position, point));
            }
        }
        let (_, position, point) = best?;
        Some(OrePoint {
            position,
            seed: self.point_seed(cell, position, point.number),
            cell_area: plane.size[0] * plane.size[1],
        })
    }
}
