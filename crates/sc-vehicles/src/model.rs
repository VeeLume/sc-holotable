//! Which vehicle records are the same ship.

use std::collections::{BTreeMap, HashMap};

use sc_extract::generated::EItemType;
use sc_extract::{Guid, LocaleKey, RecordCollection};
use sc_items::Items;

use crate::{Listing, Mounted, Port, PortContainers, Vehicle, is_editable};

/// What makes a vehicle that ship and no other: records with the same one
/// differ in paint, name and parts the player can change.
#[derive(PartialEq, Eq, Hash)]
struct Build {
    definition: String,
    geometry: Option<String>,
    mass: Option<u32>,
    health: u32,
    bounding_box: Option<[u32; 3]>,
    crew: i32,
    career: Option<LocaleKey>,
    role: Option<LocaleKey>,
    ports: Vec<(String, i32, i32)>,
    /// The item in every port the player cannot change, by port path.
    fixed: BTreeMap<String, Guid>,
}

impl Build {
    fn of(v: &Vehicle, items: &Items, containers: &PortContainers) -> Self {
        let mut ports: Vec<_> = v
            .ports
            .iter()
            .map(|p| (p.name.to_ascii_lowercase(), p.min_size, p.max_size))
            .collect();
        ports.sort();
        let mut fixed = BTreeMap::new();
        fixed_items(&v.ports, &v.stock, items, containers, &mut fixed);
        Self {
            definition: v.definition.to_ascii_lowercase(),
            geometry: v.geometry.as_ref().map(|g| g.to_ascii_lowercase()),
            mass: v.hull_mass().map(f32::to_bits),
            health: v.hull_health().to_bits(),
            bounding_box: v.bounding_box.map(|b| b.map(f32::to_bits)),
            crew: v.crew_size,
            career: v.career_key.clone(),
            role: v.role_key.clone(),
            ports,
            fixed,
        }
    }
}

/// The items below `ports` that stay with the ship, by port path. What hangs
/// below a port the player can change goes when they change it, so it does
/// not count, and neither does what an edition decorates ([`is_decor`]).
fn fixed_items(
    ports: &[Port],
    stock: &[Mounted],
    items: &Items,
    containers: &PortContainers,
    out: &mut BTreeMap<String, Guid>,
) {
    let mut stack: Vec<(&[Port], &Mounted, Vec<&Port>, String)> = stock
        .iter()
        .map(|m| (ports, m, Vec::new(), String::new()))
        .collect();
    while let Some((ports, m, mut chain, mut path)) = stack.pop() {
        let port = ports.iter().find(|p| p.name.eq_ignore_ascii_case(&m.port));
        let (Some(port), Some(item)) = (port, m.item) else {
            continue;
        };
        chain.push(port);
        if is_editable(&chain) {
            continue;
        }
        path.push('/');
        path.push_str(&m.port.to_ascii_lowercase());
        if let Some(c) = containers.get(&item) {
            for child in &m.children {
                stack.push((&c.ports, child, chain.clone(), path.clone()));
            }
        }
        if !items.get(&item).is_some_and(|i| is_decor(&i.item_type)) {
            out.insert(path, item);
        }
    }
}

/// How many items a loadout holds.
fn mounted(level: &[Mounted]) -> usize {
    let mut stack: Vec<&Mounted> = level.iter().collect();
    let mut count = 0;
    while let Some(m) = stack.pop() {
        count += usize::from(m.item.is_some());
        stack.extend(&m.children);
    }
    count
}

/// Types whose items come in a version per edition (a door in the edition's
/// colours) and change nothing about what the ship can do.
fn is_decor(t: &EItemType) -> bool {
    matches!(
        t,
        EItemType::AirTrafficController
            | EItemType::AttachedPart
            | EItemType::Button
            | EItemType::Char_Accessory_Eyes
            | EItemType::Display
            | EItemType::DockingAnimator
            | EItemType::DockingCollar
            | EItemType::Door
            | EItemType::Flair_Cockpit
            | EItemType::Light
            | EItemType::Lightgroup
            | EItemType::Misc
            | EItemType::Paints
            | EItemType::Room
            | EItemType::Seat
            | EItemType::SeatAccess
            | EItemType::SeatDashboard
            | EItemType::Sensor
            | EItemType::Usable
            | EItemType::WeaponAttachment
            | EItemType::WeaponPersonal
    )
}

/// For every offered vehicle that is another record's ship, that record
/// (see [`Vehicle::same_ship_as`]).
pub(crate) fn same_ships(
    vehicles: &HashMap<Guid, Vehicle>,
    items: &Items,
    containers: &PortContainers,
) -> HashMap<Guid, Guid> {
    // How many records of any kind carry a name: the plain ship's is on its
    // NPC records too, an edition's only on its own.
    let mut uses: HashMap<&LocaleKey, usize> = HashMap::new();
    for name in vehicles.values().filter_map(|v| v.name_key.as_ref()) {
        *uses.entry(name).or_default() += 1;
    }
    let mut insures: HashMap<Guid, usize> = HashMap::new();
    for ship in vehicles.values().filter_map(|v| v.insured_as) {
        *insures.entry(ship).or_default() += 1;
    }
    // The plainest record first, so it is the one that stands for its group.
    // Insurance tells an old Constellation from its remake, which the NPC
    // records are insured as; the parts tell a ship from the same one with a
    // module mounted (Aurora Mk II).
    let mut offered: Vec<(&Guid, &Vehicle)> = vehicles
        .iter()
        .filter(|(_, v)| v.listing != Listing::Variant)
        .collect();
    offered.sort_by_cached_key(|(g, v)| {
        let used = v.name_key.as_ref().and_then(|n| uses.get(n));
        (
            v.listing == Listing::Reward,
            std::cmp::Reverse(used.copied().unwrap_or_default()),
            v.listing != Listing::Base,
            !v.modification.is_empty(),
            std::cmp::Reverse(insures.get(g).copied().unwrap_or_default()),
            mounted(&v.stock),
            g.to_string(),
        )
    });
    let hull = |v: &Vehicle| {
        let definition = v.definition.to_ascii_lowercase();
        (definition, v.modification.to_ascii_lowercase())
    };
    let mut builds: HashMap<Build, Guid> = HashMap::new();
    let mut names: HashMap<&LocaleKey, Guid> = HashMap::new();
    let mut hulls: HashMap<(String, String), Vec<Guid>> = HashMap::new();
    let mut out = HashMap::new();
    for (&guid, v) in offered {
        let build = Build::of(v, items, containers);
        // Two records of one name are one ship to the player (the old
        // Constellations beside their remakes).
        let same = builds.get(&build).copied();
        let same = same.or_else(|| names.get(v.name_key.as_ref()?).copied());
        // A reward's fixed gun or turret can be an item of its own; its hull
        // says which ship it is, unless two ships share that hull.
        let same = same.or_else(|| match hulls.get(&hull(v)).map(Vec::as_slice) {
            Some([only]) if v.listing == Listing::Reward => Some(*only),
            _ => None,
        });
        let ship = same.unwrap_or(guid);
        if ship == guid {
            hulls.entry(hull(v)).or_default().push(guid);
        } else {
            out.insert(guid, ship);
        }
        builds.entry(build).or_insert(ship);
        if let Some(name) = &v.name_key {
            names.entry(name).or_insert(ship);
        }
    }
    out
}
