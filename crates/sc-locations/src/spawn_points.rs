//! Where a place spawns loot boxes, plants and minerals: the points
//! ([`SpawnPoint`]) and the slot configs that say what comes there
//! ([`slot_config`]).

use sc_extract::Guid;
use sc_extract::object_container::XmlNode;
use serde::{Deserialize, Serialize};

use crate::interior::{Transform, parse_transform, spelled_transform};
use crate::object_containers::ObjectContainers;

/// The tag `Harvestable/SpawnPoint`, which makes an entity a spawn point.
const SPAWN_POINT: &str = "4ba81e75-67ac-4237-918e-4c45d81c91fc";

/// The tag `EntityArea/TrackInArea/ActionArea`, which the client takes off a
/// spawn point along with [`SPAWN_POINT`].
const ACTION_AREA: &str = "00ead468-9073-485b-a6df-ca6b94053603";

/// A point where the game spawns something, by the slot config of the area
/// it is in ([`slot_config`]): a loot box, a plant, a mineral.
///
/// A socpak lists its points in one of two ways: cooked, in its member
/// [`SLOT_SPAWN_POINTS`](ObjectContainers::SLOT_SPAWN_POINTS), for itself and
/// what it nests; or as entities tagged `Harvestable/SpawnPoint`. An area
/// uses the second kind only when it holds none of the first. No socpak of
/// LIVE 5.0 has both.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpawnPoint {
    /// What may come here, sorted by ID: its kind
    /// (`Harvestable/SpawnPoint/HarvestableType/LootableContainer`, `Plant`,
    /// `Mineral`) and often what the loot is about (`Common`, `Medical`).
    /// Without the tags every such entity has for being a point.
    pub tags: Vec<Guid>,
    /// Whether it is from the cooked list.
    pub cooked: bool,
    /// The entity class the level's author previewed here, for a cooked one.
    /// What spawns can be another.
    pub preview: Option<Guid>,
    /// Where it is. A harvestable preset can move, turn and scale what
    /// spawns from there (`transformParams`).
    pub transform: Transform,
}

impl SpawnPoint {
    /// The point an `<Entity>` node of a socpak's `member` is, in the
    /// socpak's own frame; `None` for any other entity.
    pub fn of(member: &str, entity: &XmlNode) -> Option<Self> {
        let member = member.replace('\\', "/").to_ascii_lowercase();
        if member.ends_with(ObjectContainers::SLOT_SPAWN_POINTS) {
            let tags = entity.attr("tags").unwrap_or_default().split(',');
            return Some(Self {
                tags: point_tags(tags.filter_map(|t| t.trim().parse().ok())),
                cooked: true,
                preview: (entity.attr("previewEntityClass"))
                    .and_then(|v| v.trim().parse().ok())
                    .filter(|g: &Guid| !g.is_empty()),
                transform: spelled_transform(entity.attr("relativeTransform").unwrap_or_default()),
            });
        }
        let tags: Vec<Guid> = own(entity)
            .filter(|n| n.tag == "Tag")
            .filter_map(|n| n.attr("TagId")?.trim().parse().ok())
            .collect();
        let spawn_point: Guid = SPAWN_POINT.parse().expect("a valid GUID literal");
        tags.contains(&spawn_point).then(|| Self {
            tags: point_tags(tags),
            cooked: false,
            preview: None,
            transform: parse_transform(entity.attr("Pos"), entity.attr("Rotate"), None),
        })
    }
}

/// The slot config an `<Entity>` node carries (its `HarvestableComponent`):
/// what spawns at the points inside it, a `SubHarvestableConfigRecord` or a
/// `SubHarvestableMultiConfigRecord`. LIVE 5.0 has one on entities that nest
/// an object container and on Nyx I's locations.
pub fn slot_config(entity: &XmlNode) -> Option<Guid> {
    own(entity).find_map(|n| {
        let keys: &[&str] = match n.tag.as_str() {
            // Authored in place of a loose config.
            "HarvestableComponent" => &["SubConfigGUID"],
            "looseSubConfigBase" => &["multiConfigRef", "subConfigRef"],
            _ => &[],
        };
        let config = |key: &&str| n.attr(key)?.trim().parse().ok();
        keys.iter()
            .filter_map(config)
            .find(|g: &Guid| !g.is_empty())
    })
}

/// The nodes below `entity`, without those of entities nested in it.
fn own(entity: &XmlNode) -> impl Iterator<Item = &XmlNode> {
    let below = |n| <[XmlNode]>::iter(n).rev().filter(|n| n.tag != "Entity");
    let mut stack: Vec<&XmlNode> = below(&entity.children).collect();
    std::iter::from_fn(move || {
        let node = stack.pop()?;
        stack.extend(below(&node.children));
        Some(node)
    })
}

fn point_tags(tags: impl IntoIterator<Item = Guid>) -> Vec<Guid> {
    let common = [SPAWN_POINT, ACTION_AREA].map(|t| t.parse().expect("a valid GUID literal"));
    let mut tags: Vec<Guid> = (tags.into_iter())
        .filter(|t| !common.contains(t) && !t.is_empty())
        .collect();
    tags.sort_by_cached_key(Guid::to_string);
    tags.dedup();
    tags
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOT: &str = "e5c8141d-f6ca-4dfc-a164-b142cf0a8c6d";

    fn node(tag: &str, attrs: &[(&str, &str)], children: Vec<XmlNode>) -> XmlNode {
        XmlNode {
            tag: tag.into(),
            attrs: (attrs.iter())
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            children,
        }
    }

    #[test]
    fn a_cooked_point_has_its_place() {
        let entity = node(
            "Entity",
            &[
                ("relativeTransform", "Q : 0,0,0,1 | T : 1,2,3"),
                ("tags", LOOT),
            ],
            Vec::new(),
        );
        let member = "x\\metadata\\EntityComponentSlotSpawnPoint.xml";
        let p = SpawnPoint::of(member, &entity).unwrap();
        assert!(p.cooked);
        assert_eq!(p.tags, [LOOT.parse().unwrap()]);
        // Turned half around the vertical axis.
        assert_eq!(p.transform[0], [-1.0, 0.0, 0.0, 1.0]);
        assert_eq!(p.transform[2], [0.0, 0.0, 1.0, 3.0]);
    }

    #[test]
    fn a_tag_point_keeps_its_own_tags() {
        let tag = |t: &str| node("Tag", &[("TagId", t)], Vec::new());
        let inner = node(
            "Entity",
            &[],
            vec![node("Tags", &[], vec![tag(SPAWN_POINT)])],
        );
        let tags = |all: Vec<XmlNode>| node("Tags", &[], all);
        let point = node(
            "Entity",
            &[("Pos", "1,2,3")],
            vec![tags(vec![tag(SPAWN_POINT), tag(LOOT), tag(ACTION_AREA)])],
        );
        let p = SpawnPoint::of("a.entxml", &point).unwrap();
        assert_eq!(p.tags, [LOOT.parse().unwrap()]);
        assert_eq!(p.transform.map(|r| r[3]), [1.0, 2.0, 3.0]);
        // The tags of an entity inside another are not that one's.
        let outer = node("Entity", &[], vec![inner, tags(vec![tag(LOOT)])]);
        assert_eq!(SpawnPoint::of("a.entxml", &outer), None);
    }

    #[test]
    fn a_slot_config_is_found() {
        let zero = "00000000-0000-0000-0000-000000000000";
        let loose = node(
            "looseSubConfigBase",
            &[("multiConfigRef", LOOT)],
            Vec::new(),
        );
        let part = node(
            "HarvestableComponent",
            &[("SubConfigGUID", zero)],
            vec![loose],
        );
        let entity = node("Entity", &[], vec![part]);
        assert_eq!(slot_config(&entity), Some(LOOT.parse().unwrap()));
        assert_eq!(slot_config(&node("Entity", &[], Vec::new())), None);
    }
}
