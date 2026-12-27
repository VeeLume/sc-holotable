//! The fixed point pattern the client strews things on a body with.

use std::sync::OnceLock;

/// Side of the pattern, and of a cell on the face of the cube, in steps.
const SIZE: f32 = 600.0;
/// Least distance between two points, in steps.
const SPACING: f32 = 7.0;
/// Tries to put a point beside another before that one is done.
const TRIES: u32 = 30;
/// Seed of the points' own numbers.
const NUMBER_SEED: u32 = 0x21;

/// One point: whole steps from the pattern's corner, and its number.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PatternPoint {
    pub(crate) x: u16,
    pub(crate) y: u16,
    pub(crate) number: u32,
}

/// The pattern: a Poisson disc sampling the client computes once, from fixed
/// seeds. Every cell of every body uses it.
pub(crate) fn pattern() -> &'static [PatternPoint] {
    static PATTERN: OnceLock<Vec<PatternPoint>> = OnceLock::new();
    PATTERN.get_or_init(|| {
        let points = poisson_disc();
        let numbers = mt19937(NUMBER_SEED, points.len());
        let mut out: Vec<PatternPoint> = (points.iter().zip(numbers))
            .map(|(&[x, y], number)| PatternPoint {
                x: x as u16,
                y: y as u16,
                number,
            })
            .collect();
        out.sort_by_key(|p| (p.x, p.y));
        out
    })
}

/// 0..1 from a counter.
fn random(counter: u32) -> f32 {
    const M: u32 = 0x9E37_79B9;
    let x = (counter ^ 0x00BC_602F).wrapping_mul(M);
    let y = (x >> 26) ^ (x << 6) ^ x;
    let z = y.wrapping_mul(M);
    let hash = ((z << 5) ^ (z >> 12)).wrapping_add(z);
    hash as f32 * 2.328_306_4e-10
}

/// Bridson's algorithm in the client's order and in `f32`, both of which
/// decide where the points end up.
fn poisson_disc() -> Vec<[f32; 2]> {
    let per_step = 1.0 / (SPACING * 0.999 / 2.0f32.sqrt());
    let side = (SIZE * per_step).ceil() as usize;
    let slot = |at: f32| (at * per_step) as usize;
    let near = |at: f32| {
        let slot = |at: f32| ((at * per_step) as i64).clamp(0, side as i64 - 1) as usize;
        slot(at - SPACING)..=slot(at + SPACING)
    };
    let mut grid: Vec<Option<usize>> = vec![None; side * side];
    let mut points = vec![[random(0) * SIZE, random(1) * SIZE]];
    let mut counter = 2;
    grid[slot(points[0][1]) * side + slot(points[0][0])] = Some(0);
    let mut open = vec![0];
    while !open.is_empty() {
        let pick = (random(counter) * (f64::from(open.len() as u32) - 0.0001) as f32) as usize;
        counter += 1;
        let from = open[pick];
        let mut placed = None;
        for _ in 0..TRIES {
            let [dx, dy] = loop {
                let step = [counter, counter + 1].map(|c| random(c) * 4.0 - 2.0);
                counter += 2;
                let square = step[1] * step[1] + step[0] * step[0];
                if square > 1.0 && square <= 4.0 {
                    break step;
                }
            };
            let [x, y] = [
                dx * SPACING + points[from][0],
                dy * SPACING + points[from][1],
            ];
            if !(0.0..=SIZE).contains(&x) || !(0.0..=SIZE).contains(&y) {
                continue;
            }
            let crowded = near(y).any(|row| {
                near(x).any(|column| {
                    grid[row * side + column].is_some_and(|other| {
                        let [ox, oy] = points[other];
                        let (ox, oy) = (x - ox, y - oy);
                        other != from && oy * oy + ox * ox < SPACING * SPACING
                    })
                })
            });
            if !crowded {
                placed = Some([x, y]);
                break;
            }
        }
        match placed {
            Some([x, y]) => {
                grid[slot(y) * side + slot(x)] = Some(points.len());
                open.push(points.len());
                points.push([x, y]);
            }
            None => {
                open.swap_remove(pick);
            }
        }
    }
    points
}

/// The first `count` outputs of MT19937.
fn mt19937(seed: u32, count: usize) -> Vec<u32> {
    const N: usize = 624;
    let mut words = vec![seed];
    for i in 1..N {
        let last = words[i - 1];
        words.push(
            (last ^ (last >> 30))
                .wrapping_mul(1_812_433_253)
                .wrapping_add(i as u32),
        );
    }
    for i in N..N + count {
        let y = (words[i - N] & 0x8000_0000) | (words[i - N + 1] & 0x7FFF_FFFF);
        let odd = if y & 1 == 1 { 0x9908_B0DF } else { 0 };
        words.push(words[i - N + 397] ^ (y >> 1) ^ odd);
    }
    (words[N..].iter())
        .map(|&word| {
            let mut y = word;
            y ^= y >> 11;
            y ^= (y << 7) & 0x9D2C_5680;
            y ^= (y << 15) & 0xEFC6_0000;
            y ^ (y >> 18)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_mt19937() {
        let outputs = mt19937(5489, 10_000);
        assert_eq!((outputs[0], outputs[9_999]), (3_499_211_612, 4_123_659_995));
    }

    /// Against the pattern as first worked out from the client in Python,
    /// whose points match rocks measured in game.
    #[test]
    fn pattern_is_the_clients() {
        let points = pattern();
        let at = |i: usize| (points[i].x, points[i].y, points[i].number);
        assert_eq!(points.len(), 4584);
        assert_eq!(at(0), (0, 14, 3_836_481_754));
        assert_eq!(at(1), (0, 38, 2_726_327_328));
        assert_eq!(at(4583), (599, 596, 3_523_601_217));
    }
}
