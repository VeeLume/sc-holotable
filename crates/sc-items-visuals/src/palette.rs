//! Tint palettes (`TintPaletteTree` records): the three colour entries a
//! LayerBlend layer's `PaletteTint` 1 / 2 / 3 picks from, plus glass and
//! decal colours.

use std::collections::HashMap;

use sc_extract::generated::{Handle, SRGB8, TintEntry, TintPalette};
use sc_extract::{DataPools, Datacore, Guid, Material, RecordCollection};
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::PaletteRef;

/// One `TintPalette` node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Palette {
    pub name: String,
    /// Entries A, B, C (`PaletteTint` 1, 2, 3).
    pub entries: [PaletteEntry; 3],
    /// `glassColor`, sRGB bytes.
    pub glass: Option<[u8; 3]>,
    /// `decalTexture`; empty when the palette has none.
    pub decal_texture: String,
    /// `decalColorR` / `G` / `B`, sRGB bytes.
    pub decal_colors: [Option<[u8; 3]>; 3],
    /// Named children a [`PaletteRef::child`] selects.
    pub children: Vec<Palette>,
}

/// A `TintEntry`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PaletteEntry {
    /// `tintColor`, sRGB bytes; multiplies the layer colour.
    pub tint: [u8; 3],
    /// `specColor`, sRGB bytes; replaces the F0 of a layer whose `TintMode`
    /// tints the specular (0 or 2).
    pub spec: [u8; 3],
    /// 0..=255; multiplies the layer's gloss (as `glossiness / 255`).
    pub glossiness: u8,
}

/// Every `TintPaletteTree` record's root palette, keyed by record GUID.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Palettes {
    by_guid: HashMap<Guid, Palette>,
    /// Record name (after `TintPaletteTree.`, lower case) → record.
    #[serde(default)]
    by_name: HashMap<String, Guid>,
}

/// The palette the client falls back to
/// (`Libs/Foundry/Records/TintPalettes/default`, a constant in it).
const DEFAULT: &str = "default";

impl Palettes {
    /// The empty collection.
    pub fn new() -> Self {
        Self::default()
    }

    pub fn build(datacore: &Datacore) -> Self {
        let store = datacore.records();
        let pools = &store.pools;
        let by_guid = store
            .records
            .multi_feature
            .tint_palette_tree
            .iter()
            .filter_map(|(&guid, &h)| {
                let tree = h.get(pools)?;
                Some((guid, palette(tree.root?, pools)?))
            })
            .collect();
        let by_name = (store.records.multi_feature.tint_palette_tree.keys())
            .filter_map(|guid| {
                let record = datacore.db().record(guid)?;
                let (_, name) = record.name()?.split_once('.')?;
                Some((name.to_ascii_lowercase(), *guid))
            })
            .collect::<HashMap<_, _>>();
        if !by_name.contains_key(DEFAULT) {
            warn!("no TintPaletteTree record named {DEFAULT}");
        }
        Self { by_guid, by_name }
    }

    /// The palette a [`PaletteRef`] points at: the record's root, or its
    /// child named [`PaletteRef::child`] (case-insensitive).
    pub fn resolve(&self, r: &PaletteRef) -> Option<&Palette> {
        let root = self.by_guid.get(&r.record)?;
        if r.child.is_empty() {
            return Some(root);
        }
        root.children
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(&r.child))
    }

    /// The palette a path names, as game files outside the DCB write it: a
    /// `.mtl`'s `DefaultPalette`, an object container's entities and brushes.
    /// `None` when there is no such record.
    ///
    /// The client reads such a path by its last segment only, as the name of
    /// a `TintPaletteTree` record without regard to case, so `no_tint`, a
    /// record that moved folders and `F:/…/Generic/no_tint` are all found,
    /// and one with an extension (`….xml`) is not. `|name` after it picks a
    /// child, `<321>` gives each of the [`entries`](Palette::entries) the
    /// entry of that number instead. (Read in the 4.10 client,
    /// `CTintPaletteManager::LoadTintPalette`.)
    ///
    /// ```
    /// # let palettes = sc_items_visuals::Palettes::new();
    /// let path = "Libs/Foundry/Records/TintPalettes/Generic/gen_cyan_grey_darkgrey_a<321>";
    /// if let Some(palette) = palettes.by_path(path) {
    ///     println!("PaletteTint 1 is {:?}", palette.entries[0].tint);
    /// }
    /// ```
    pub fn by_path(&self, path: &str) -> Option<Palette> {
        let (path, swizzle) = match path.split_once('<') {
            Some((path, rest)) => (path, rest.split_once('>').map(|(s, _)| s)),
            None => (path, None),
        };
        let (path, child) = path.split_once('|').unwrap_or((path, ""));
        let name = path.rsplit(['/', '\\', ':']).next()?;
        // By name because the files hold no GUID and the client does the same.
        let record = *self.by_name.get(&name.to_ascii_lowercase())?;
        let child = child.to_string();
        let mut palette = self.resolve(&PaletteRef { record, child })?.clone();
        if let Some(&[a, b, c]) = swizzle.map(str::as_bytes) {
            let entry = |digit: u8| usize::from(digit.saturating_sub(b'0').clamp(1, 3)) - 1;
            palette.entries = [a, b, c].map(|digit| palette.entries[entry(digit)]);
        }
        Some(palette)
    }

    /// The palette the client draws `material` with where the entity names
    /// none: the material's [`default_palette`](Material::default_palette),
    /// or the record `default` (white, grey, dark) when it has none or names
    /// a record that does not exist. (Read in the 4.10 and 5.0 clients:
    /// `CRenderProxy` asks the slot's palette, then the entity's, then its
    /// material's.) `None` only when the DCB has no `default`.
    pub fn of_material(&self, material: &Material) -> Option<Palette> {
        let own = material.default_palette.as_deref();
        own.and_then(|path| self.by_path(path))
            .or_else(|| self.by_path(DEFAULT))
    }
}

impl RecordCollection for Palettes {
    type Item = Palette;

    fn get(&self, guid: &Guid) -> Option<&Palette> {
        self.by_guid.get(guid)
    }

    fn len(&self) -> usize {
        self.by_guid.len()
    }

    fn iter(&self) -> impl Iterator<Item = (&Guid, &Palette)> + '_ {
        self.by_guid.iter()
    }
}

fn srgb(h: Option<Handle<SRGB8>>, pools: &DataPools) -> Option<[u8; 3]> {
    let c = h?.get(pools)?;
    Some([c.r, c.g, c.b].map(|v| v.min(255) as u8))
}

fn entry(h: Option<Handle<TintEntry>>, pools: &DataPools) -> PaletteEntry {
    let Some(e) = h.and_then(|h| h.get(pools)) else {
        return PaletteEntry::default();
    };
    PaletteEntry {
        tint: srgb(e.tint_color, pools).unwrap_or_default(),
        spec: srgb(e.spec_color, pools).unwrap_or_default(),
        glossiness: e.glossiness.min(255) as u8,
    }
}

fn palette(h: Handle<TintPalette>, pools: &DataPools) -> Option<Palette> {
    let p = h.get(pools)?;
    Some(Palette {
        name: p.name.clone(),
        entries: [
            entry(p.entry_a, pools),
            entry(p.entry_b, pools),
            entry(p.entry_c, pools),
        ],
        glass: srgb(p.glass_color, pools),
        decal_texture: p.decal_texture.clone(),
        decal_colors: [
            srgb(p.decal_color_r, pools),
            srgb(p.decal_color_g, pools),
            srgb(p.decal_color_b, pools),
        ],
        children: p
            .children
            .iter()
            .filter_map(|c| palette(*c, pools))
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn palettes() -> Palettes {
        let entry = |n: u8| PaletteEntry {
            tint: [n; 3],
            ..PaletteEntry::default()
        };
        let palette = |name: &str, n: u8, children| Palette {
            name: name.into(),
            entries: [entry(n + 1), entry(n + 2), entry(n + 3)],
            glass: None,
            decal_texture: String::new(),
            decal_colors: [None; 3],
            children,
        };
        let (default, grey) = (Guid::from_bytes([1; 16]), Guid::from_bytes([2; 16]));
        Palettes {
            by_guid: HashMap::from([
                (default, palette("", 0, vec![])),
                (grey, palette("", 10, vec![palette("Accent_B", 20, vec![])])),
            ]),
            by_name: HashMap::from([("default".into(), default), ("gen_grey".into(), grey)]),
        }
    }

    fn tints(p: Option<Palette>) -> Option<[u8; 3]> {
        Some(p?.entries.map(|e| e.tint[0]))
    }

    #[test]
    fn a_path_is_its_last_segment_with_child_and_swizzle() {
        let p = palettes();
        let at = |path| tints(p.by_path(path));
        assert_eq!(at("Libs/TintPalettes/Generic/Gen_Grey"), Some([11, 12, 13]));
        assert_eq!(at("gen_grey"), Some([11, 12, 13]));
        assert_eq!(at(r"F:\\game\\gen_grey<321>"), Some([13, 12, 11]));
        assert_eq!(at("x/gen_grey|accent_b<113>"), Some([21, 21, 23]));
        assert_eq!(at("x/gen_grey|nope"), None);
        assert_eq!(at("x/gen_grey.xml"), None);
        assert_eq!(at("x/gen_grey<32>"), Some([11, 12, 13]));
        assert_eq!(at(""), None);
    }

    #[test]
    fn a_material_without_a_known_palette_takes_the_default() {
        let of = |attrs: &str| {
            let mtl = format!("<Material Shader=\"Illum\" {attrs} />");
            tints(palettes().of_material(&Material::parse(mtl.as_bytes()).unwrap()))
        };
        assert_eq!(of("DefaultPalette=\"x/gen_grey\""), Some([11, 12, 13]));
        assert_eq!(of("DefaultPalette=\"x/gone\""), Some([1, 2, 3]));
        assert_eq!(of(""), Some([1, 2, 3]));
    }
}
