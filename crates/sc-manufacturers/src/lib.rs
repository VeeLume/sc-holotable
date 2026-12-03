//! Manufacturer registry over the DCB's `SCItemManufacturer` records.
//!
//! The DCB contains ~100 manufacturer records referenced from thousands of
//! item/ship/weapon records. [`Manufacturers`] provides GUID-keyed
//! and code-keyed lookup. Moved out of `sc-extract` (it's domain data, not
//! a generic DCB primitive); build it explicitly via [`Manufacturers::build`].
//!
//! # Codes are not unique
//!
//! `Code` is a label, not a key: on LIVE 4.10 `MIS` is shared by MISC,
//! MISC_ENV, MRAI and MRAI_2025, `RSI` by RSI and RSI_2025, `GAM` by GAMA
//! and GAMA_2026, and XIAN has no code at all. It also differs from the
//! prefix of a ship's class name (`MRAI_Pulse` is made by `MIS`).
//! [`Manufacturers::by_code`] therefore returns every match; to find the
//! manufacturer of one item or ship, follow its typed manufacturer
//! reference with [`RecordCollection::get`] instead.
//!
//! # Walk
//!
//! Typed pool surface (`scitemmanufacturer` feature): reads the typed
//! `code` field, the `SCItemLocalization` keys and the Building Blocks
//! brand style directly.
//!
//! # Not yet modelled: manufacturer *kind*
//!
//! `SCItemManufacturer` has **no kind/type field** — yet CIG uses these
//! records in at least three distinct ways (observed in live data):
//!   1. **genuine manufacturers** (ships, weapons, components),
//!   2. **shops** (e.g. CenterMass),
//!   3. **UI / paints / logos** — odd cases; e.g. a paint reuses the *locale*
//!      of the ship manufacturer but is a separate manufacturer entry.
//!
//! The distinction is **emergent from how a manufacturer is referenced**, not
//! a field on the record, so classifying it needs referencing-side analysis.
//! Deferred until a consumer needs it. The typed `logo*` fields and the
//! other Reference fields (`dashboard_canvas_config`, …) are also available
//! on the record for the UI/paint use case when that lands.

use std::collections::HashMap;

use sc_extract::generated::{RecordLookup, SCItemManufacturer};
use sc_extract::{DataPools, Guid, LocaleKey, RecordStore};
use serde::{Deserialize, Serialize};

// Re-export the canonical accessor trait (get / iter / len / values) so consumers
// can bring it into scope alongside the collection.
pub use sc_extract::RecordCollection;

/// A single manufacturer entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manufacturer {
    /// The manufacturer's GUID (stable across game patches).
    pub guid: Guid,
    /// Short code, e.g. `"GATS"` / `"AEGS"` (the record's `Code` field).
    pub code: String,
    /// Localization key for the full name, e.g. `"@manufacturer_NameGATS"`.
    /// Resolve via [`sc_extract::LocaleMap::resolve`].
    pub name_key: Option<LocaleKey>,
    /// Localization key for the description.
    pub description_key: Option<LocaleKey>,
    /// The manufacturer's Building Blocks brand style
    /// (`buildingBlocksStyle`, a `BuildingBlocks_Style` record), e.g.
    /// Drake's `S_DRAK_HUD`. Its ships' HUD text fields are styled under
    /// it: pass it as the brand to `sc_ui::TextFields::resolve`.
    pub ui_style: Option<Guid>,
}

/// Flat lookup over every `SCItemManufacturer` record in the DCB.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Manufacturers {
    by_guid: HashMap<Guid, Manufacturer>,
    by_code: HashMap<String, Vec<Guid>>,
}

impl Manufacturers {
    /// Construct an empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Build the registry from a parsed [`RecordStore`] (typed
    /// `SCItemManufacturer` pool). Build once, share by reference.
    pub fn build(store: &RecordStore) -> Self {
        let pools = &store.pools;
        let mut registry = Self::new();
        for (&guid, &handle) in &store.records.multi_feature.scitem_manufacturer {
            let Some(m) = handle.get(pools) else {
                continue;
            };
            registry.insert(manufacturer_for(guid, m, pools));
        }
        registry
    }

    /// Insert or replace a manufacturer. Maintains both indices.
    pub fn insert(&mut self, manufacturer: Manufacturer) {
        let guid = manufacturer.guid;
        if let Some(existing) = self.by_guid.get(&guid)
            && let Some(guids) = self.by_code.get_mut(&existing.code)
        {
            guids.retain(|g| *g != guid);
            if guids.is_empty() {
                self.by_code.remove(&existing.code);
            }
        }
        if !manufacturer.code.is_empty() {
            let guids = self.by_code.entry(manufacturer.code.clone()).or_default();
            guids.push(guid);
            guids.sort_by_key(|g| g.to_string());
        }
        self.by_guid.insert(guid, manufacturer);
    }

    /// Every manufacturer whose short code is `code` (case-sensitive),
    /// ordered by GUID. Codes are shared (see the crate docs), so expect
    /// more than one; an empty code matches nothing.
    ///
    /// ```no_run
    /// use sc_manufacturers::{Manufacturers, RecordCollection};
    ///
    /// # fn demo(store: &sc_extract::RecordStore) {
    /// let manufacturers = Manufacturers::build(store);
    /// for guid in manufacturers.by_code("RSI") {
    ///     let m = manufacturers.get(guid).expect("indexed");
    ///     println!("{} {:?}", m.code, m.ui_style);
    /// }
    /// # }
    /// ```
    pub fn by_code(&self, code: &str) -> &[Guid] {
        self.by_code.get(code).map_or(&[], Vec::as_slice)
    }
}

impl sc_extract::RecordCollection for Manufacturers {
    type Item = Manufacturer;

    fn get(&self, guid: &Guid) -> Option<&Manufacturer> {
        self.by_guid.get(guid)
    }

    fn len(&self) -> usize {
        self.by_guid.len()
    }

    fn iter(&self) -> impl Iterator<Item = (&Guid, &Manufacturer)> + '_ {
        self.by_guid.iter()
    }
}

/// Project one typed `SCItemManufacturer` into a [`Manufacturer`]. Shared by
/// [`Manufacturers::build`] and [`ManufacturersBuilder`].
fn manufacturer_for(guid: Guid, m: &SCItemManufacturer, pools: &DataPools) -> Manufacturer {
    let (name_key, description_key) = match m.localization.and_then(|h| h.get(pools)) {
        Some(loc) => (non_empty(&loc.name), non_empty(&loc.description)),
        None => (None, None),
    };
    Manufacturer {
        guid,
        code: m.code.clone(),
        name_key,
        description_key,
        ui_style: m.building_blocks_style,
    }
}

/// `Some(owned)` only when the key isn't the empty string.
fn non_empty(key: &LocaleKey) -> Option<LocaleKey> {
    (!key.as_str().is_empty()).then(|| key.clone())
}

/// [`sc_extract::RecordVisitor`] that builds a [`Manufacturers`] in a
/// bundled walk. Declares interest in `SCItemManufacturer` records. Equivalent
/// to [`Manufacturers::build`] but fusible with other visitors.
#[derive(Default)]
pub struct ManufacturersBuilder {
    inner: Manufacturers,
}

impl sc_extract::RecordVisitor for ManufacturersBuilder {
    type Output = Manufacturers;

    fn interest(&self) -> sc_extract::Interest {
        sc_extract::Interest::Types(&["SCItemManufacturer"])
    }

    fn visit(&mut self, item: sc_extract::VisitItem<'_>) {
        let store = item.store;
        let Some(handle) = SCItemManufacturer::lookup(&store.records, &item.guid) else {
            return;
        };
        let Some(m) = handle.get(&store.pools) else {
            return;
        };
        self.inner
            .insert(manufacturer_for(item.guid, m, &store.pools));
    }

    fn finish(self) -> Manufacturers {
        self.inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(byte: u8) -> Guid {
        Guid::from_bytes([byte; 16])
    }

    fn make(guid: Guid, code: &str) -> Manufacturer {
        Manufacturer {
            guid,
            code: code.to_string(),
            name_key: Some(LocaleKey::new(format!("@manufacturer_Name{code}"))),
            description_key: Some(LocaleKey::new(format!("@manufacturer_Desc{code}"))),
            ui_style: None,
        }
    }

    #[test]
    fn new_registry_is_empty() {
        let reg = Manufacturers::new();
        assert!(reg.is_empty());
        assert_eq!(reg.len(), 0);
    }

    #[test]
    fn insert_and_lookup() {
        let mut reg = Manufacturers::new();
        reg.insert(make(g(1), "GATS"));
        reg.insert(make(g(2), "AEGS"));
        assert_eq!(reg.get(&g(1)).map(|m| m.code.as_str()), Some("GATS"));
        assert_eq!(reg.by_code("AEGS"), &[g(2)]);
        assert!(reg.by_code("MISSING").is_empty());
        assert_eq!(reg.values().count(), 2);
    }

    #[test]
    fn shared_code_returns_every_match() {
        let mut reg = Manufacturers::new();
        reg.insert(make(g(2), "RSI"));
        reg.insert(make(g(1), "RSI"));
        reg.insert(make(g(3), "MIS"));
        assert_eq!(reg.by_code("RSI"), &[g(1), g(2)]);
        assert_eq!(reg.by_code("MIS"), &[g(3)]);
    }

    #[test]
    fn empty_code_is_not_indexed() {
        let mut reg = Manufacturers::new();
        reg.insert(make(g(1), ""));
        assert!(reg.by_code("").is_empty());
        assert_eq!(reg.len(), 1);
    }

    #[test]
    fn insert_replaces_and_updates_code_index() {
        let mut reg = Manufacturers::new();
        reg.insert(make(g(1), "OldCode"));
        reg.insert(make(g(2), "OldCode"));
        reg.insert(make(g(1), "NewCode"));
        assert_eq!(reg.len(), 2);
        assert_eq!(reg.by_code("OldCode"), &[g(2)]);
        assert_eq!(reg.by_code("NewCode"), &[g(1)]);
        reg.insert(make(g(1), "NewCode"));
        assert_eq!(reg.by_code("NewCode"), &[g(1)]);
    }

    #[test]
    fn serde_round_trip() {
        let mut reg = Manufacturers::new();
        reg.insert(make(g(1), "GATS"));
        let json = serde_json::to_string(&reg).unwrap();
        let decoded: Manufacturers = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.by_code("GATS"), &[g(1)]);
    }
}
