//! Item ports: what a port takes and whether it can be changed.

use sc_extract::generated::{EItemSubType, EItemType};
use sc_extract::{Guid, LocaleKey, PortType, PriorityGroup, VehiclePort};
use sc_items::Item;
use serde::{Deserialize, Serialize};

/// One item port, from a vehicle's hull XML or an entity's DCB port
/// container (the two are merged on a vehicle; items' child ports only come
/// from the DCB).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Port {
    pub name: String,
    pub display_name: Option<LocaleKey>,
    pub source: PortSource,
    /// What it takes; see [`fits`].
    pub types: Vec<PortType>,
    pub min_size: i32,
    pub max_size: i32,
    /// `flags`, split on spaces as authored (a leading `$` kept); see
    /// [`has_flag`].
    pub flags: Vec<String>,
    /// `portTags`: tags it offers the items below it.
    pub port_tags: Vec<String>,
    /// `requiredTags` / `RequiredPortTags`: tags an item must carry.
    pub required_tags: Vec<String>,
    /// `SItemPortDef.defaultItem`: the item it holds when a loadout names
    /// none (DCB ports only).
    pub default_item: Option<Guid>,
    /// The tags a [`PriorityGroup`] names to claim the item here
    /// (`controllableTags`, `SItemPortDef.controllableTag`).
    #[serde(default)]
    pub controllable_tags: Vec<String>,
    /// What the occupant of a seat here controls (`UserDef`,
    /// `SCItemControlSeatParams.userControl`); see [`Crew`](crate::Crew).
    #[serde(default)]
    pub user_control: Vec<PriorityGroup>,
    /// What the item here controls (`UsableDef`, `usableControl`).
    #[serde(default)]
    pub usable_control: Vec<PriorityGroup>,
    /// `Pitch` / `Yaw` (`PitchLimit` / `YawLimit`), least and most, degrees:
    /// how far what sits here may turn, whatever its own range is. A
    /// thruster's port that names none holds it still.
    #[serde(default)]
    pub pitch: Option<[f32; 2]>,
    #[serde(default)]
    pub yaw: Option<[f32; 2]>,
}

/// Where a [`Port`] is defined.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PortSource {
    /// The vehicle XML's `<Part class="ItemPort">`.
    Hull,
    /// The entity's `SItemPortContainerComponentParams.Ports`.
    Entity,
}

impl Port {
    pub(crate) fn from_hull(name: &str, p: &VehiclePort) -> Self {
        Self {
            name: name.to_string(),
            display_name: p
                .display_name
                .as_deref()
                .map(|k| LocaleKey::new(format!("@{k}"))),
            source: PortSource::Hull,
            types: p.types.clone(),
            min_size: p.min_size,
            max_size: p.max_size,
            flags: p.flags.clone(),
            port_tags: p.port_tags.clone(),
            required_tags: p.required_tags.clone(),
            default_item: None,
            controllable_tags: p.controllable_tags.clone(),
            user_control: p.user_control.clone(),
            usable_control: p.usable_control.clone(),
            pitch: p.pitch,
            yaw: p.yaw,
        }
    }
}

/// Why an item does not fit a port.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Misfit {
    /// Its `AttachDef.Type` / `SubType` is not among the port's types.
    Type,
    /// Its size is outside the port's range.
    Size,
    /// It lacks these of the port's required tags.
    PortTags(Vec<String>),
    /// These of its own required tags are offered by nothing above it.
    ItemTags(Vec<String>),
}

/// Whether `item` fits `port`, with `offered` the tags available from above
/// it: the port's own `portTags`, every ancestor port's and item's, the
/// vehicle XML's `itemPortTags` and the vehicle entity's tags (see
/// [`Vehicle::offered_tags`](crate::Vehicle::offered_tags)).
///
/// The rule is inferred from the data; the client check was not decompiled.
/// On the vehicles LIVE 5.0 offers players it rejects 1.2 % of the stock
/// attachments on ports the player can change ([`is_editable`]) and 4.1 % of
/// those on locked ports, which the game fills by force (`just verify
/// stock_fits`). The rule:
/// the item's type is one of the port's, and its sub-type one of that
/// type's listed sub-types (any when none is listed, and an `UNDEFINED`
/// sub-type passes; a port that lists no types at all is not judged on
/// type); its size lies within the port's range; it carries
/// every tag the port requires; and every tag it requires is offered.
/// Tags compare without a leading `$` and without case.
///
/// A sub-type the bindings do not know ([`EItemSubType::Unrecognized`])
/// still matches an item with the same value, but does not narrow the
/// list: a list of only such entries takes every sub-type. On LIVE 4.10.3,
/// 314 ports list such values: a flag (`$editable`: the Drake Marauder's
/// power plants), an item type (`CargoGrid`, `Misc`) or an empty entry.
/// Read as a restriction, they refused 20 of the 126 items the game's own
/// loadouts put there, the Marauder's stock power plants among them; now
/// every one passes (`power_plant_ports_probe`). On stale bindings a port
/// that lists only a sub-type newer than them takes every sub-type.
pub fn fits(port: &Port, item: &Item, offered: &[&str]) -> Result<(), Misfit> {
    let type_ok = port.types.is_empty()
        || port.types.iter().any(|t| {
            t.item_type == item.item_type
                && (item.item_sub_type == EItemSubType::UNDEFINED
                    || t.sub_types.contains(&item.item_sub_type)
                    || t.sub_types
                        .iter()
                        .all(|s| matches!(s, EItemSubType::Unrecognized(_))))
        });
    if !type_ok {
        return Err(Misfit::Type);
    }
    if item.size < port.min_size || item.size > port.max_size {
        return Err(Misfit::Size);
    }
    let missing: Vec<String> = port
        .required_tags
        .iter()
        .filter(|t| !item.tags.iter().any(|i| same_tag(i, t)))
        .cloned()
        .collect();
    if !missing.is_empty() {
        return Err(Misfit::PortTags(missing));
    }
    let unmet: Vec<String> = item
        .required_tags
        .iter()
        .filter(|t| !offered.iter().any(|o| same_tag(o, t)))
        .cloned()
        .collect();
    if !unmet.is_empty() {
        return Err(Misfit::ItemTags(unmet));
    }
    Ok(())
}

fn same_tag(a: &str, b: &str) -> bool {
    a.trim_start_matches('$')
        .eq_ignore_ascii_case(b.trim_start_matches('$'))
}

/// Whether the last port of `chain` (outermost port first) has `flag`.
///
/// Client code (LIVE 4.10, `HasFlag`): flags compare without case and
/// without a leading `$`. A port without the flag inherits it from its
/// ancestors, except a flag written with `$`, which holds for its own port
/// only. So `uneditable` locks a whole subtree (thrusters), `$uneditable`
/// only its port (a gimbal whose gun can still be swapped).
pub fn has_flag(chain: &[&Port], flag: &str) -> bool {
    let Some((own, ancestors)) = chain.split_last() else {
        return false;
    };
    let matches = |f: &String| f.trim_start_matches('$').eq_ignore_ascii_case(flag);
    own.flags.iter().any(matches)
        || ancestors
            .iter()
            .any(|p| p.flags.iter().any(|f| !f.starts_with('$') && matches(f)))
}

/// Whether the last port of `chain` can be changed by the player: it lists
/// at least one type, and it is not [`has_flag`] `uneditable`, unless only an
/// ancestor locks it and it says `editable` itself.
///
/// That exception is for ports the player changes by hand, not on the
/// loadout screen: the client's port check there (LIVE 4.10) looks for
/// `uneditable` alone, but the data writes `editable` below a locked port
/// exactly where players do swap parts (a relay's fuses, the Fortune's
/// salvage modules in its fixed head, the 100i's missiles). It opens that
/// port only, not those below it. Inferred from the data.
///
/// A port that takes nothing but salvage heads is locked too, whatever its
/// flags say: the Fortune's is `uneditable`, the Vulture's and the MOTH's
/// `editable`, the Reclaimer's neither. The head is part of the ship, which
/// tunes it with an item of its own (`Salvage_Buff_Modifier_Reclaimer`:
/// speed, radius, efficiency); the player changes the modules in it. Players
/// and spviewer say so, no field does. The data agrees where it lists what a
/// player owns: insurance (`GlobalItemRecovery`), persistence and the shops'
/// buying list name `SalvageModifier` and not `SalvageHead`, while mining has
/// both its head and its modules there. The loadout screen's settings do list
/// the head. (Tractor beams of size 3 are `SalvageHead` items too; no offered
/// ship has a mount for them alone.)
///
/// A port that lists no types offers the player nothing to choose: on LIVE
/// 4.10's listed vehicles such ports hold fixed systems (life support,
/// relays, fuel controllers, the Skylark's lockers), erkul shows them
/// locked and the game does not let the player swap them, though some
/// carry an `editable` flag. Inferred from the data; the client's loadout
/// screen was not decompiled.
pub fn is_editable(chain: &[&Port]) -> bool {
    let Some(port) = chain.last() else {
        return false;
    };
    let head = |t: &PortType| t.item_type == EItemType::SalvageHead;
    if port.types.iter().all(head) {
        // No type at all included.
        return false;
    }
    let own = |flag| has_flag(&[*port], flag);
    !own("uneditable") && (own("editable") || !has_flag(chain, "uneditable"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn port(flags: &[&str]) -> Port {
        Port {
            name: "p".into(),
            display_name: None,
            source: PortSource::Hull,
            types: vec![PortType {
                item_type: EItemType::WeaponGun,
                sub_types: vec![EItemSubType::Gun],
            }],
            min_size: 2,
            max_size: 3,
            flags: flags.iter().map(|s| s.to_string()).collect(),
            port_tags: vec![],
            required_tags: vec![],
            default_item: None,
            controllable_tags: vec![],
            user_control: vec![],
            usable_control: vec![],
            pitch: None,
            yaw: None,
        }
    }

    fn gun(size: i32, sub: EItemSubType) -> Item {
        Item {
            name_key: None,
            short_name_key: None,
            desc_key: None,
            item_type: EItemType::WeaponGun,
            item_sub_type: sub,
            size,
            grade: 1,
            tags: vec![],
            required_tags: vec![],
            mass: None,
            inventory: None,
            occupancy: None,
            resource_container: None,
        }
    }

    #[test]
    fn fit_rule() {
        let p = port(&[]);
        assert_eq!(fits(&p, &gun(3, EItemSubType::Gun), &[]), Ok(()));
        assert_eq!(fits(&p, &gun(4, EItemSubType::Gun), &[]), Err(Misfit::Size));
        assert_eq!(fits(&p, &gun(1, EItemSubType::Gun), &[]), Err(Misfit::Size));
        assert_eq!(
            fits(&p, &gun(2, EItemSubType::Rocket), &[]),
            Err(Misfit::Type)
        );
        // An UNDEFINED sub-type passes a sub-type list.
        assert_eq!(fits(&p, &gun(2, EItemSubType::UNDEFINED), &[]), Ok(()));
        let mut cooler = gun(2, EItemSubType::Gun);
        cooler.item_type = EItemType::Cooler;
        assert_eq!(fits(&p, &cooler, &[]), Err(Misfit::Type));
        // A port listing no types is not judged on type.
        let mut open = port(&[]);
        open.types.clear();
        assert_eq!(fits(&open, &cooler, &[]), Ok(()));
        // An unknown sub-type does not narrow the list (Marauder:
        // `subtypes="$editable"`), but still matches its own value.
        let mut stray = port(&[]);
        stray.types[0].sub_types = vec![EItemSubType::Unrecognized("$editable".into())];
        assert_eq!(fits(&stray, &gun(2, EItemSubType::Rocket), &[]), Ok(()));
        stray.types[0].sub_types.push(EItemSubType::Gun);
        assert_eq!(
            fits(&stray, &gun(2, EItemSubType::Rocket), &[]),
            Err(Misfit::Type)
        );
        let newer = EItemSubType::Unrecognized("NewSub".into());
        assert_eq!(fits(&stray, &gun(2, newer.clone()), &[]), Err(Misfit::Type));
        stray.types[0].sub_types.push(newer.clone());
        assert_eq!(fits(&stray, &gun(2, newer), &[]), Ok(()));

        // Tags compare without `$` and case.
        let mut locked = port(&[]);
        locked.required_tags = vec!["$Ship_Base".into()];
        let mut item = gun(2, EItemSubType::Gun);
        assert_eq!(
            fits(&locked, &item, &[]),
            Err(Misfit::PortTags(vec!["$Ship_Base".into()]))
        );
        item.tags = vec!["ship_base".into()];
        assert_eq!(fits(&locked, &item, &[]), Ok(()));
        item.required_tags = vec!["gimbalMount".into()];
        assert_eq!(
            fits(&locked, &item, &["Other"]),
            Err(Misfit::ItemTags(vec!["gimbalMount".into()]))
        );
        assert_eq!(fits(&locked, &item, &["$GimbalMount"]), Ok(()));
    }

    #[test]
    fn flag_inheritance() {
        let locked_tree = port(&["uneditable"]);
        let locked_port = port(&["$uneditable"]);
        let free = port(&["editable"]);
        let plain = port(&[]);
        // `uneditable` locks the subtree, `$uneditable` only its port.
        assert!(!is_editable(&[&locked_tree]));
        assert!(!is_editable(&[&locked_tree, &plain]));
        // A port's own `editable` opens it (the Fortune's salvage modules),
        // but not what hangs below, and not against its own `uneditable`.
        assert!(is_editable(&[&locked_tree, &free]));
        assert!(!is_editable(&[&locked_tree, &free, &plain]));
        assert!(!is_editable(&[&port(&["editable", "uneditable"])]));
        assert!(!is_editable(&[&locked_port]));
        assert!(is_editable(&[&locked_port, &free]));
        assert!(is_editable(&[&free]));
        // Case and the `$` do not matter on the port itself.
        assert!(has_flag(&[&port(&["$UnEditable"])], "uneditable"));
        assert!(!has_flag(&[], "uneditable"));
    }

    #[test]
    fn salvage_head_is_fixed() {
        // Vulture: the head's port is `editable`, its modules' too.
        let mut head = port(&["editable"]);
        head.types[0].item_type = EItemType::SalvageHead;
        assert!(!is_editable(&[&head]));
        assert!(is_editable(&[&head, &port(&["editable"])]));
    }

    #[test]
    fn typeless_port_is_locked() {
        // Centaurus `hardpoint_life_support`: no types, flagged `editable`.
        let mut life_support = port(&["editable"]);
        life_support.types.clear();
        assert!(!is_editable(&[&life_support]));
        assert!(!is_editable(&[]));
    }
}
