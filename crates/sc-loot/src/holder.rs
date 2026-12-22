//! What loot sits in: containers, weapon racks, corpses, NPCs.

use std::collections::{HashMap, HashSet};

use sc_extract::generated::EItemType;
use sc_extract::{Datacore, Guid, RecordCollection};
use sc_items::Items;
use sc_tags::Tags;
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use crate::{LootableKind, Lootables};

/// The tags that tell holders apart, by GUID (they survive a rename).
mod tag {
    /// `Harvestable ▸ Type ▸ LootableContainer` and what is below it.
    pub const CONTAINER: &str = "2fcefd2d-f5d3-4c6a-b62f-3cc48d517e7d";
    pub const MEDICAL: &str = "395063ec-e8cf-49eb-be72-8165c6e2cab7";
    pub const MILITARY: &str = "143e44f9-50a5-4205-8a59-520f2cd67a27";
    pub const UNMARKED: &str = "c990e8e9-afa1-48d6-ae61-f1e0bbf6f305";
    pub const SMALL: &str = "e5ad2355-fcb4-43ae-9622-729fc4102393";
    pub const MEDIUM: &str = "22b9f409-4241-4a9c-ab4c-b4db9f5f2b0c";
    pub const LARGE: &str = "498607e7-57f5-4915-b96f-3b00648cc6f5";
    /// `LootGeneration ▸ LootSize ▸ Small / Medium / Large`.
    pub const LOOT_SMALL: &str = "b05a61ac-7583-4db0-abe4-2f12534f0db8";
    pub const LOOT_MEDIUM: &str = "b33df3fb-f7b4-4cef-bffb-1a6a2f17e330";
    pub const LOOT_LARGE: &str = "91f728d1-2a43-4a21-bcbb-d34a42c623b7";
    /// `Missions ▸ ItemType ▸ Corpse`.
    pub const CORPSE: &str = "d39e9aab-419c-499b-99e1-f594463eaf48";
    /// `Missions ▸ MissionType ▸ Cave ▸ Cave_Corpse`.
    pub const CAVE_CORPSE: &str = "59eb76b1-434d-41e0-9671-15a82d5648d4";
    /// `Missions ▸ ItemSize`: something carried by hand or beam.
    pub const ITEM_SIZE: &str = "12377a1a-b1d4-4a35-b324-f0e1ecf83a2f";

    pub const ALL: [&str; 13] = [
        CONTAINER,
        MEDICAL,
        MILITARY,
        UNMARKED,
        SMALL,
        MEDIUM,
        LARGE,
        LOOT_SMALL,
        LOOT_MEDIUM,
        LOOT_LARGE,
        CORPSE,
        CAVE_CORPSE,
        ITEM_SIZE,
    ];
}

/// What kind of thing holds loot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HolderKind {
    /// A crate, chest or cabinet (tag `Harvestable ▸ Type ▸
    /// LootableContainer`).
    Container(ContainerKind),
    /// A dead body placed in the world (tag `Missions ▸ ItemType ▸ Corpse`
    /// or `Cave_Corpse`).
    Corpse,
    /// An NPC, looted once it is down (item type `NOITEM_Player`).
    Npc,
    /// A placed usable (item type `Usable`): on LIVE 5.0 the four weapon
    /// racks.
    Usable,
    /// Something to carry off that holds items itself (a tag below
    /// `Missions ▸ ItemSize`): a personal box, a 1 SCU storage container.
    Carryable,
    /// None of these.
    Other,
}

/// How a container is marked. This is its look, not what is in it: what it
/// can hold is its table's drops. Contents such as weapons, armor or food
/// stand only in the record names (`Lootable_Container_Weapon_Small_Rare`),
/// so they are not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ContainerKind {
    /// `Medical_Container`.
    Medical,
    /// `Military_Container`.
    Military,
    /// `Unmarked_Container`.
    Unmarked,
    /// The data does not say (most of the plain and all Contested Zone
    /// containers on LIVE 5.0).
    Unspecified,
}

/// A container's size class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum HolderSize {
    Small,
    Medium,
    Large,
}

/// What one entity that holds loot is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Holder {
    pub kind: HolderKind,
    /// A container's size, where its tags give one.
    pub size: Option<HolderSize>,
}

/// Every entity a loot config fills or sits on, keyed by its
/// `EntityClassDefinition` GUID: look up
/// [`DropSource::container`](crate::DropSource::container).
///
/// Kinds come from entity tags and the item type, never from names. The
/// game's own names do not help a reader ("Standard Container" for most
/// crates), so a label is the consumer's.
///
/// ```no_run
/// use sc_loot::{Drops, Holders, Lootables, RecordCollection};
///
/// # fn f(datacore: &sc_extract::Datacore, items: &sc_items::Items,
/// #      tags: &sc_tags::Tags, lootables: &Lootables, drops: &Drops,
/// #      item: &sc_extract::Guid) {
/// let holders = Holders::build(datacore, items, tags, lootables);
/// for drop in drops.get(item).into_iter().flatten() {
///     let source = drops.source(drop);
///     let holder = source.container.and_then(|c| holders.get(&c));
///     println!("{:.1} % in {holder:?}", drop.chance * 100.0);
/// }
/// # }
/// ```
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Holders {
    by_guid: HashMap<Guid, Holder>,
}

impl Holders {
    /// The empty collection.
    pub fn new() -> Self {
        Self::default()
    }

    /// Classify every lootable entity and every container a loot slot
    /// spawns.
    pub fn build(datacore: &Datacore, items: &Items, tags: &Tags, lootables: &Lootables) -> Self {
        for t in tag::ALL {
            if !tags.contains(&guid(t)) {
                warn!(tag = t, "holder tag missing: loot holders misread");
            }
        }
        let store = datacore.records();
        let ecds = &store.records.multi_feature.entity_class_definition;
        let mut by_guid = HashMap::new();
        for (lootable, l) in lootables.iter() {
            let own = (l.kind == LootableKind::Entity).then_some(*lootable);
            for entity in l.configs.iter().filter_map(|c| c.container).chain(own) {
                by_guid.entry(entity).or_insert_with(|| {
                    // Its own tags and everything above them.
                    let mut all: HashSet<Guid> = HashSet::new();
                    if let Some(ecd) = ecds.get(&entity).and_then(|h| h.get(&store.pools)) {
                        for t in &ecd.tags {
                            all.insert(*t);
                            all.extend(tags.ancestors(t).map(|a| a.guid));
                        }
                    }
                    classify(&all, items.get(&entity).map(|i| &i.item_type))
                });
            }
        }
        info!(holders = by_guid.len(), "loot holders built");
        Self { by_guid }
    }
}

fn guid(s: &str) -> Guid {
    s.parse().expect("a valid GUID literal")
}

/// `tags`: the entity's tags with all their ancestors.
fn classify(tags: &HashSet<Guid>, item_type: Option<&EItemType>) -> Holder {
    let has = |t: &str| tags.contains(&guid(t));
    if has(tag::CONTAINER) {
        let kind = if has(tag::MEDICAL) {
            ContainerKind::Medical
        } else if has(tag::MILITARY) {
            ContainerKind::Military
        } else if has(tag::UNMARKED) {
            ContainerKind::Unmarked
        } else {
            ContainerKind::Unspecified
        };
        let size = if has(tag::SMALL) || has(tag::LOOT_SMALL) {
            Some(HolderSize::Small)
        } else if has(tag::MEDIUM) || has(tag::LOOT_MEDIUM) {
            Some(HolderSize::Medium)
        } else if has(tag::LARGE) || has(tag::LOOT_LARGE) {
            Some(HolderSize::Large)
        } else {
            None
        };
        return Holder {
            kind: HolderKind::Container(kind),
            size,
        };
    }
    let kind = if has(tag::CORPSE) || has(tag::CAVE_CORPSE) {
        HolderKind::Corpse
    } else if item_type == Some(&EItemType::NOITEM_Player) {
        HolderKind::Npc
    } else if item_type == Some(&EItemType::Usable) {
        HolderKind::Usable
    } else if has(tag::ITEM_SIZE) {
        HolderKind::Carryable
    } else {
        HolderKind::Other
    };
    Holder { kind, size: None }
}

impl RecordCollection for Holders {
    type Item = Holder;

    fn get(&self, guid: &Guid) -> Option<&Holder> {
        self.by_guid.get(guid)
    }

    fn len(&self) -> usize {
        self.by_guid.len()
    }

    fn iter(&self) -> impl Iterator<Item = (&Guid, &Holder)> + '_ {
        self.by_guid.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_by_tag_then_type() {
        let of = |t: &[&str], ty: Option<EItemType>| {
            classify(&t.iter().map(|t| guid(t)).collect(), ty.as_ref())
        };
        let holder = |kind, size| Holder { kind, size };
        assert_eq!(
            of(&[tag::CONTAINER, tag::MEDICAL, tag::MEDIUM], None),
            holder(
                HolderKind::Container(ContainerKind::Medical),
                Some(HolderSize::Medium)
            )
        );
        assert_eq!(
            of(&[tag::CONTAINER, tag::LOOT_SMALL], None),
            holder(
                HolderKind::Container(ContainerKind::Unspecified),
                Some(HolderSize::Small)
            )
        );
        let corpse = of(&[tag::CORPSE], Some(EItemType::NOITEM_Player));
        assert_eq!(corpse, holder(HolderKind::Corpse, None));
        let npc = of(&[], Some(EItemType::NOITEM_Player));
        assert_eq!(npc, holder(HolderKind::Npc, None));
        let rack = of(&[], Some(EItemType::Usable));
        assert_eq!(rack, holder(HolderKind::Usable, None));
        let carried = of(&[tag::ITEM_SIZE], Some(EItemType::Misc));
        assert_eq!(carried, holder(HolderKind::Carryable, None));
        assert_eq!(of(&[], None), holder(HolderKind::Other, None));
    }
}
