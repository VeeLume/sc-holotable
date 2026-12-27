//! The start value of one particular rock, and the client's generator.

use serde::{Deserialize, Serialize};

use crate::sim::Draw;

/// The start value the game rolls one particular rock from
/// ([`Composition::roll_rock`](crate::Composition::roll_rock)). The client
/// makes it from where the rock spawns and the entity id its planet has on
/// the shard, so the same place on the same shard always gives the same rock,
/// also after it was mined and came back.
///
/// Read from the client (LIVE 5.0) and checked with rocks scanned on Pyro II.
/// It holds with the data of the build the rock spawned in: an older session
/// needs the data of its own patch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RockSeed(u32);

impl RockSeed {
    /// A rock on the ground of a planet or moon with the terrain Stanton and
    /// Pyro use (not Nyx I, whose ore is placed another way).
    ///
    /// - `point`: the seed of the terrain pattern point the deposit is on.
    /// - `index`: which rock of the deposit, from 0.
    /// - `planet`: the planet's entity id. Each shard has its own; the game
    ///   log prints it (`Planet 'pyro2' (entity 990425190437)`).
    ///
    /// Rocks in asteroid fields and caves have another kind of place, which
    /// is not covered.
    ///
    /// ```
    /// # use sc_mining::RockSeed;
    /// let first = RockSeed::on_surface(1_450_415_381, 0, 990_425_190_437);
    /// let second = RockSeed::on_surface(1_450_415_381, 1, 990_425_190_437);
    /// assert_ne!(first, second);
    /// ```
    pub fn on_surface(point: u32, index: u32, planet: u64) -> Self {
        // The place id's three coordinates, which a rock on the ground leaves
        // at i64::MAX.
        const NO_POSITION: u64 = i64::MAX as u64;
        let id = u64::from(point.wrapping_add(index));
        let place = [NO_POSITION, NO_POSITION, id]
            .into_iter()
            .fold(NO_POSITION, mix) as u32;
        Self(
            place
                ^ (place << 6)
                    .wrapping_add(place >> 2)
                    .wrapping_add(GOLDEN_RATIO)
                    .wrapping_add(planet as u32),
        )
    }

    pub(crate) fn draws(self) -> MersenneTwister {
        MersenneTwister::new(self.0)
    }
}

const GOLDEN_RATIO: u32 = 0x9E37_79B9;

/// Boost's `hash_combine`, 64 bit.
fn mix(hash: u64, value: u64) -> u64 {
    hash ^ (hash << 6)
        .wrapping_add(hash >> 2)
        .wrapping_add(u64::from(GOLDEN_RATIO))
        .wrapping_add(value)
}

const N: usize = 624;
const M: usize = 397;

/// MT19937, which the client rolls rocks with.
pub(crate) struct MersenneTwister {
    state: [u32; N],
    next: usize,
}

impl MersenneTwister {
    fn new(seed: u32) -> Self {
        let mut state = [seed; N];
        for i in 1..N {
            let previous = state[i - 1];
            state[i] = (previous ^ (previous >> 30))
                .wrapping_mul(1_812_433_253)
                .wrapping_add(i as u32);
        }
        Self { state, next: N }
    }

    fn next(&mut self) -> u32 {
        if self.next == N {
            for i in 0..N {
                let y = (self.state[i] & 0x8000_0000) | (self.state[(i + 1) % N] & 0x7FFF_FFFF);
                let odd = if y & 1 == 1 { 0x9908_B0DF } else { 0 };
                self.state[i] = self.state[(i + M) % N] ^ (y >> 1) ^ odd;
            }
            self.next = 0;
        }
        let mut y = self.state[self.next];
        self.next += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9D2C_5680;
        y ^= (y << 15) & 0xEFC6_0000;
        y ^ (y >> 18)
    }
}

impl Draw for MersenneTwister {
    fn unit(&mut self) -> f32 {
        self.next() as f32 / (1u64 << 32) as f32
    }
}

#[cfg(test)]
mod tests {
    use sc_extract::Guid;

    use super::*;
    use crate::{Composition, Part};

    /// The planet's entity id on the shard the rocks were scanned on.
    const PYRO2: u64 = 990_425_190_437;

    /// The 10,000th output for the default seed, which the C++ standard
    /// gives as the check for `std::mt19937`.
    #[test]
    fn is_mt19937() {
        let mut g = MersenneTwister::new(5489);
        assert_eq!(g.next(), 3_499_211_612);
        assert_eq!((1..10_000).map(|_| g.next()).last(), Some(4_123_659_995));
    }

    fn composition(minimum: u32, parts: &[(f32, f32)]) -> Composition {
        Composition {
            guid: Guid::default(),
            deposit_name: Default::default(),
            minimum_distinct_elements: minimum,
            parts: (parts.iter())
                .map(|&(min_percentage, max_percentage)| Part {
                    element: Some(Guid::default()),
                    min_percentage,
                    max_percentage,
                    probability: 1.0,
                    curve_exponent: 1.0,
                    quality_scale: 1.0,
                })
                .collect(),
        }
    }

    /// Hundredths of a percent, cut as the scanner cuts them.
    fn scan(c: &Composition, point: u32, index: u32) -> Vec<u32> {
        c.roll_parts(&mut RockSeed::on_surface(point, index, PYRO2).draws())
            .iter()
            .map(|(e, _)| (e.fraction * 10_000.0) as u32)
            .collect()
    }

    /// Two deposits scanned near Sunset Mesa on Pyro II (LIVE 5.0,
    /// 2026-12-27), with the parts their records had then. The qualities are
    /// checked against the game data in `sc-verify`.
    #[test]
    fn scanned_rocks() {
        let tin = composition(3, &[(9.7, 15.7), (24.3, 74.3), (5.0, 10.0)]);
        for (index, want) in [
            [1030, 4547, 585],
            [1294, 2527, 834],
            [1236, 7333, 908],
            [1368, 2678, 660],
        ]
        .iter()
        .enumerate()
        {
            assert_eq!(scan(&tin, 1_450_415_381, index as u32), want);
        }
        let glacosite = composition(1, &[(50.0, 100.0)]);
        for (index, want) in [
            (0, 7924),
            (2, 8614),
            (4, 6184),
            (8, 6681),
            (13, 5451),
            (17, 6528),
            (18, 7556),
            (19, 5912),
        ] {
            assert_eq!(scan(&glacosite, 1_307_337_004, index), [want]);
        }
    }
}
