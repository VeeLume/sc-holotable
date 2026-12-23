//! The ships missions can spawn, from both sides: by ship and by mission.

use std::collections::HashMap;

use sc_extract::{Guid, RecordCollection};
use sc_missions::{Encounter, Missions, ShipSlot};
use sc_vehicles::Vehicles;
use serde::{Deserialize, Serialize};
use tracing::info;

/// A kind of spawn a ship can come out of: one mission's slots that agree
/// on the pool size and the tag. The data says that the ship is possible,
/// never how likely it is: a slot's weight picks between options, not
/// between the ships of an option.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SpawnSlot {
    /// The mission ([`Missions`] key).
    pub mission: Guid,
    /// How many different vehicles the slot can spawn, this one included.
    pub pool: usize,
    /// The slot carries the `ItemPortsUnlocked` spawn flag
    /// ([`sc_missions::TagBag::item_ports_unlocked`]). By its name the
    /// ship's parts can then be taken; that is not verified in game, and
    /// its absence is no proof that they cannot.
    pub ports_unlocked: bool,
}

/// Every vehicle some mission's ship slot can spawn, keyed by its
/// `EntityClassDefinition` GUID, each with the [`SpawnSlot`]s it can come
/// out of, in contract order and without repeats.
///
/// Spawn queries also match records that are no vehicles (armor pieces,
/// NPCs); those are left out, and do not count towards
/// [`SpawnSlot::pool`]. LIVE 5.0: 684 vehicles (`just verify ship_spawns`).
///
/// The parts of a spawned ship are the
/// [`Mount`](crate::Mount)s of its stock:
/// [`Acquisitions::mounted_on`](crate::Acquisitions::mounted_on).
///
/// ```no_run
/// use sc_acquisitions::{RecordCollection, ShipSpawns};
/// use sc_missions::Missions;
/// use sc_vehicles::Vehicles;
///
/// # fn f(missions: &Missions, vehicles: &Vehicles) {
/// let spawns = ShipSpawns::build(missions, vehicles);
/// for (ship, slots) in spawns.iter() {
///     let tagged = slots.iter().filter(|s| s.ports_unlocked).count();
///     println!("{ship}: {} slots, {tagged} with unlocked ports", slots.len());
/// }
/// for mission in &missions.contracts {
///     println!("{}: {} ships", mission.id, spawns.by_mission(&mission.id).len());
/// }
/// # }
/// ```
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ShipSpawns {
    by_vehicle: HashMap<Guid, Vec<SpawnSlot>>,
    by_mission: HashMap<Guid, Vec<Guid>>,
}

impl ShipSpawns {
    /// The empty collection.
    pub fn new() -> Self {
        Self::default()
    }

    /// Collect the candidates of every mission's ship slots that are
    /// `vehicles`.
    pub fn build(missions: &Missions, vehicles: &Vehicles) -> Self {
        let slots = missions.contracts.iter().flat_map(|m| {
            m.encounters
                .iter()
                .filter_map(|e| match e {
                    Encounter::Ships(s) => Some(s),
                    _ => None,
                })
                .flat_map(|s| &s.phases)
                .flat_map(|p| p.all_options())
                .map(|slot| (m.id, slot))
        });
        let out = Self::collect(slots, |g| vehicles.contains(g));
        info!(
            vehicles = out.by_vehicle.len(),
            missions = out.by_mission.len(),
            "ship spawns built"
        );
        out
    }

    fn collect<'a>(
        slots: impl Iterator<Item = (Guid, &'a ShipSlot)>,
        is_vehicle: impl Fn(&Guid) -> bool,
    ) -> Self {
        let mut out = Self::default();
        for (mission, slot) in slots {
            // One candidate per entity record, so no repeats within a slot.
            let pool: Vec<Guid> = slot
                .candidates
                .iter()
                .map(|c| c.entity_guid)
                .filter(&is_vehicle)
                .collect();
            let spawn = SpawnSlot {
                mission,
                pool: pool.len(),
                ports_unlocked: slot.positive.item_ports_unlocked(),
            };
            for vehicle in pool {
                let ships = out.by_mission.entry(mission).or_default();
                if !ships.contains(&vehicle) {
                    ships.push(vehicle);
                }
                let spawns = out.by_vehicle.entry(vehicle).or_default();
                // A mission's slots follow each other, so its earlier
                // entries are at the end.
                if !spawns
                    .iter()
                    .rev()
                    .take_while(|s| s.mission == mission)
                    .any(|s| *s == spawn)
                {
                    spawns.push(spawn);
                }
            }
        }
        out
    }

    /// The vehicles a mission can spawn; empty for a mission without ship
    /// slots or whose queries match no vehicle.
    pub fn by_mission(&self, mission: &Guid) -> &[Guid] {
        self.by_mission.get(mission).map_or(&[], Vec::as_slice)
    }
}

impl RecordCollection for ShipSpawns {
    type Item = Vec<SpawnSlot>;

    fn get(&self, guid: &Guid) -> Option<&Vec<SpawnSlot>> {
        self.by_vehicle.get(guid)
    }

    fn len(&self) -> usize {
        self.by_vehicle.len()
    }

    fn iter(&self) -> impl Iterator<Item = (&Guid, &Vec<SpawnSlot>)> + '_ {
        self.by_vehicle.iter()
    }
}

#[cfg(test)]
mod tests {
    use sc_missions::{ShipCandidate, TagBag};

    use super::*;

    fn guid(n: u8) -> Guid {
        format!("{n:08x}-0000-0000-0000-000000000000")
            .parse()
            .unwrap()
    }

    fn slot(ships: &[u8], unlocked: bool) -> ShipSlot {
        let mut positive = TagBag::default();
        if unlocked {
            positive
                .guids
                .push(TagBag::ITEM_PORTS_UNLOCKED.parse().unwrap());
            positive.names.push("ItemPortsUnlocked".into());
        }
        ShipSlot {
            concurrent: 1,
            weight: 1.0,
            candidates: ships
                .iter()
                .map(|&n| ShipCandidate {
                    size: 1,
                    entity_guid: guid(n),
                })
                .collect(),
            initial_damage_settings: None,
            include_location_ai_spawn_tags: false,
            positive,
            negative: TagBag::default(),
            markup: TagBag::default(),
            entity: TagBag::default(),
        }
    }

    /// Record 9 is no vehicle: not listed, not in the pool size. Equal
    /// slots of a mission merge, different ones stay apart.
    #[test]
    fn collects_vehicles_by_ship_and_mission() {
        let (a, b) = (slot(&[1, 2, 9], false), slot(&[1], true));
        let slots = [
            (guid(100), &a),
            (guid(100), &a),
            (guid(100), &b),
            (guid(101), &b),
        ];
        let s = ShipSpawns::collect(slots.into_iter(), |g| *g != guid(9));
        assert_eq!(s.len(), 2);
        assert!(!s.contains(&guid(9)));
        let spawn = |m, pool, ports_unlocked| SpawnSlot {
            mission: guid(m),
            pool,
            ports_unlocked,
        };
        assert_eq!(
            s.get(&guid(1)).unwrap(),
            &[
                spawn(100, 2, false),
                spawn(100, 1, true),
                spawn(101, 1, true)
            ]
        );
        assert_eq!(s.get(&guid(2)).unwrap(), &[spawn(100, 2, false)]);
        assert_eq!(s.by_mission(&guid(100)), [guid(1), guid(2)]);
        assert_eq!(s.by_mission(&guid(101)), [guid(1)]);
        assert!(s.by_mission(&guid(102)).is_empty());
    }
}
