//! Entities of one class in an object container.

use sc_extract::object_container::{Socpak, XmlNode, decode};
use sc_extract::{AssetSource, Guid, Result};

/// The files of a container that list entities.
const LISTS: [&str; 4] = [".ale", ".soc", ".pla", ".entxml"];

/// Every entity of `class` in a container itself, not in those it nests.
pub(crate) fn entities_of(
    assets: &AssetSource,
    container: &str,
    class: Guid,
) -> Result<Vec<XmlNode>> {
    let mut pak = Socpak::open(assets.read_data(container)?)?;
    let mut out = Vec::new();
    for i in 0..pak.len() {
        let name = pak.name(i).unwrap_or_default().to_ascii_lowercase();
        if !LISTS.iter().any(|end| name.ends_with(end)) {
            continue;
        }
        let Some(list) = decode(&pak.read(i)?)? else {
            continue;
        };
        let is_wanted = |n: &&XmlNode| {
            let of = n.attr("EntityClassGUID");
            of.and_then(|g| g.parse().ok()) == Some(class)
        };
        out.extend(list.find_all("Entity").filter(is_wanted).cloned());
    }
    Ok(out)
}

/// The parameters of one component of an entity, by their DataCore type.
pub(crate) fn component<'a>(entity: &'a XmlNode, params: &str) -> Option<&'a XmlNode> {
    (entity.descendants()).find(|n| n.attr("__type") == Some(params))
}

/// A number of a component; `None` when it is left out, for the default of
/// the entity's class.
pub(crate) fn number(node: &XmlNode, key: &str) -> Option<f64> {
    node.attr(key)?.trim().parse().ok()
}

/// Where an entity stands in its container, m.
pub(crate) fn position(entity: &XmlNode) -> [f64; 3] {
    let at = entity.attr("Pos").map(|raw| {
        let mut parts = raw.split(',').map(|v| v.trim().parse().unwrap_or(0.0));
        std::array::from_fn(|_| parts.next().unwrap_or(0.0))
    });
    at.unwrap_or_default()
}
