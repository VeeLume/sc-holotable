//! Loot tables, what their entries pick, and what carries them — a domain
//! crate.
//!
//! - [`LootTables`]: every loot table of both generations the DCB holds
//!   (`LootTable` and `LootTableV3Record`), normalised into one model: a
//!   table holds weighted [`TableArchetype`]s, an [`Archetype`] weighted
//!   [`LootEntry`]s, and each entry a [`Selector`] with the items it picks
//!   resolved. [`LootTables::by_item`] answers "which tables can drop this".
//! - [`Lootables`]: every record a loot table is attached to — entities and
//!   NPC actors with a `LootGenerationComponentParams` (corpses, actors), and
//!   `SubHarvestableConfigRecord`s and `SubHarvestableMultiConfigRecord`s
//!   whose slots carry a loot config (world containers such as weapon racks
//!   and crates) — each with its
//!   [`LootConfig`]s (table, pool filter, chance to generate, secondary
//!   choices, fullness).
//! - [`LootPlacements`]: where lootables sit in the world (object
//!   containers, live p4k) and the star-map places they belong to, with
//!   the nearest named outpost for loot that only reaches a planet or moon
//!   ([`Near`]).
//! - [`Holders`]: what loot sits in, a container of some kind and size, a
//!   corpse, an NPC.
//! - Chances: [`LootTables::shares`] (an item's chance to be one pick, from
//!   the weights) and [`LootTables::simulate`] (whole fills rolled as the
//!   client fills a container; see [`Odds`] for the rules).
//!
//! # What can be picked (client 4.10.197)
//!
//! The pool is the client's loot item database
//! (`CLootGenerationDatabase::InitializeItemDatabase`): every entity class
//! carrying the tag `LootGeneration.CanGenerateAsLoot` (or one below it).
//! The client also leaves out a class whose occupancy volume it cannot
//! determine; that check is not modelled. Items are the records
//! [`sc_items::Items`] holds.
//!
//! A tag selector ([`TagTerm`]) picks an item when every positive tag is the
//! item's own tag or an ancestor of one (`EntityClassDefinition.tags`, the
//! [`sc_tags::Tags`] tree) and no negative tag is
//! (`ReverseTagLookupTable::FindItems`: per positive tag the union over its
//! subtree, intersected, the negative tags' items subtracted). The data
//! agrees: 65 selector terms match no item exactly but do through the tree,
//! e.g. "Sustenance" (`Item/Sustenance`) (`tag_match_dig`). A v2 entry's
//! term is its tag plus `additionalTags`, less the archetype's
//! `excludedTags`.
//!
//! A pool filter ([`PoolFilter`]) narrows what a lootable's tables can pick.
//! A sequence starts with what its first step admits; a `Cumulative` step
//! keeps the items it admits, an `Additive` step adds the items it admits
//! back (the ASD delving filter drops faction and special-event items, then
//! adds the location's event items).
//!
//! Since 5.0 most of this comes from themes ([`LootConfig::themes`]): a
//! `LootThemeRecord` bundles a pool filter with secondary layers, e.g. one
//! per rarity and one per weapon type. The client (5.0.205) takes a v3
//! config's themes, pool filter and secondary choices as one list: an item
//! must pass every filter, and the layers follow each other in list order
//! (themes first here; the order against `secondaryChoices` is INFERRED and
//! touches 4 configs).
//!
//! Themes also come from around a config. A slot preset
//! (`SubHarvestableMultiConfigRecord`) sits on an area, and each tag point
//! in there spawns the preset's entry its tags pick
//! ([`Lootable::entry_for`]); the preset's `lootThemes` (faction, wealth,
//! event) and those of the entry's slot config (often the rarity) apply to
//! every loot config in it. That the slot config's own themes join the same
//! list is INFERRED. An entity with a loot config of its own takes only the
//! themes of the place, not the preset's (client `FUN_14413b830`); on LIVE
//! 5.0 no slot spawns one (`just verify loot`). The weapon racks a slot spawns
//! without a config hold a fixed weapon and no loot table, so they are not
//! listed here.
//!
//! A place adds themes as well: on Nyx I, sectors, clusters and locations
//! carry a `HierarchicalContextualDataPresetRecord` ([`LootContext`]), whose
//! themes (faction, wealth) apply to all loot below, unless an inner one
//! ignores them. [`LootPlacement::themes`] says which apply where, and
//! [`Lootables::config_at`] a config under them.
//!
//! [`LootPlacements`] counts what stands at each place;
//! [`Lootables::spots`] says where in a place it stands and with which
//! chance.
//!
//! A pick goes down a decision tree (`MakeArchetypeDecisionTree`): an entry
//! of the archetype, then one entry of each secondary layer — a v2
//! archetype's own groups, or for a v3 table the lootable's
//! `secondaryChoices` — each keeping the items it matches and dropping the
//! branches left empty. So an item drops only if it matches one entry of
//! every layer. [`LootTables::drops`] lists what a [`LootConfig`] can yield
//! under these rules; whether an item fits its container is left to
//! [`LootTables::simulate`].
//!
//! ```no_run
//! use sc_extract::{AssetConfig, AssetData, AssetSource, Datacore};
//! use sc_items::Items;
//! use sc_loot::{Lootables, LootTables, RecordCollection};
//! use sc_tags::Tags;
//!
//! let install = sc_discovery::discover_primary()?;
//! let assets = AssetSource::from_install(&install)?;
//! let data = AssetData::extract(&assets, &AssetConfig::standard())?;
//! let datacore = Datacore::parse(&assets, &data)?;
//! let items = Items::build(datacore.records());
//! let tags = Tags::build(datacore.records());
//! let tables = LootTables::build(&datacore, &items, &tags);
//! let lootables = Lootables::build(&datacore, &tables);
//! for (guid, lootable) in lootables.iter().take(3) {
//!     for config in &lootable.configs {
//!         let picks = config.tables().filter_map(|t| tables.get(&t)).count();
//!         println!("{guid}: {picks} tables");
//!     }
//! }
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod chance;
mod drops;
mod holder;
mod placement;
mod spots;

use std::collections::{HashMap, HashSet};

pub use chance::{DropChance, MAX_RESULTS, Odds};
pub use drops::{Drop, DropSource, Drops};
pub use holder::{ContainerKind, Holder, HolderKind, HolderSize, Holders};
pub use placement::{Found, LootPlacement, LootPlacements, NEAR_RANGE, Near, Placed, Surroundings};
pub use sc_extract::RecordCollection;
use sc_extract::generated as dcb;
use sc_extract::generated::*;
use sc_extract::{DataPools, Datacore, Guid, Handle};
use sc_tags::Tags;
use serde::{Deserialize, Serialize};
pub use spots::{LootSpot, SpotAt};
use tracing::{debug, info, warn};

/// A `TagsDNFTerm`: every positive tag, no negative one. See the crate docs
/// for how it matches.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagTerm {
    pub positive: Vec<Guid>,
    pub negative: Vec<Guid>,
}

/// What a loot entry picks from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Selector {
    /// Items matching a tag term.
    Tags(TagTerm),
    /// These entity classes (`EntityClassList_Manual`).
    Entities(Vec<Guid>),
    /// A selector kind not modelled.
    Other {
        type_name: String,
        struct_index: u32,
    },
}

/// Which loot system a table belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Generation {
    /// `LootTable` / `LootArchetype`.
    V2,
    /// `LootTableV3Record` / `LootArchetypeV3Record`.
    V3,
}

/// One weighted pick of an [`Archetype`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LootEntry {
    pub name: String,
    pub weight: f32,
    pub selector: Selector,
    /// The items the selector picks.
    pub items: Vec<Guid>,
    /// The stack size range (`StackSize`), when authored.
    pub stack: Option<(i32, i32)>,
    /// What spawns along with a pick (v3 `ArchetypeOptionalDataV3_SpawnWith`).
    pub spawn_with: Vec<SpawnWith>,
}

/// A v3 `SpawnWith`: extra items that come with an entry's pick.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpawnWith {
    pub name: String,
    /// `chanceToSpawnWith`.
    pub chance: f32,
    /// `amountToSpawn`, when authored.
    pub amount: Option<(i32, i32)>,
    pub selector: Selector,
    pub items: Vec<Guid>,
}

/// A secondary group of a pick: a v2 archetype's `secondaryOrGroups` (on
/// LIVE 4.10 all rarity bands, `LootGeneration/LootRarity/Common` …
/// `Legendary`) or one layer of a lootable's v3 secondary choices
/// (manufacturer, rarity and faction weights, `V3ManufacturerWeights_*` /
/// `V3SecondaryChoices_*`; the manufacturer ones end in an "Anything else"
/// entry with no positive tag). It adds no items of its own: a pick keeps
/// only the items that match one of its entries, then one entry is chosen
/// by weight among those left (client `MakeArchetypeDecisionTree`). A v2
/// archetype's [`LootEntry::items`] are already narrowed by its groups; a
/// lootable's v3 layers narrow in [`LootTables::drops`]. Test an item
/// against an entry with [`LootTables::selects`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SecondaryGroup {
    pub name: String,
    pub entries: Vec<SecondaryEntry>,
    /// The tags of the `LootThemeRecord` the layer belongs to; empty for one
    /// that is no theme's.
    #[serde(default)]
    pub theme_tags: Vec<Guid>,
}

/// One weighted band of a [`SecondaryGroup`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SecondaryEntry {
    pub name: String,
    pub weight: f32,
    pub selector: Selector,
    /// The themes whose layers a pick skips after this entry
    /// (`LootSubThemeModifier_Ignore`), by theme tags: any of the terms. A
    /// faction's own gear skips the flavour weights this way.
    #[serde(default)]
    pub ignores: Vec<TagTerm>,
}

impl SecondaryEntry {
    /// The layers of `rest` a pick still goes through after this entry
    /// (client `FUN_144154940`).
    pub(crate) fn remaining<'a>(&self, rest: &[&'a SecondaryGroup]) -> Vec<&'a SecondaryGroup> {
        let ignored = |layer: &SecondaryGroup| {
            !layer.theme_tags.is_empty() && selects_theme(&self.ignores, &layer.theme_tags)
        };
        rest.iter().copied().filter(|l| !ignored(l)).collect()
    }
}

/// Whether a `LootThemeSelector_Tags` selects a theme with these tags: one
/// of its terms does.
fn selects_theme(terms: &[TagTerm], tags: &[Guid]) -> bool {
    terms.iter().any(|term| {
        term.positive.iter().all(|t| tags.contains(t))
            && !term.negative.iter().any(|t| tags.contains(t))
    })
}

/// A loot archetype: weighted entries (and, in v2, the weightings of their
/// picks).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Archetype {
    /// The archetype record; `None` when authored inline in a v3 table.
    pub record: Option<Guid>,
    pub entries: Vec<LootEntry>,
    pub secondary: Vec<SecondaryGroup>,
}

/// One weighted archetype of a [`LootTable`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TableArchetype {
    /// The v3 entry's `name`; empty in v2.
    pub name: String,
    pub weight: f32,
    pub archetype: Archetype,
    /// v2 `numberOfResultsConstraints` (min, max).
    pub results: Option<(i32, i32)>,
    /// v3 `LootTableOptionalDataV3_ChanceToExist`.
    pub chance_to_exist: Option<f32>,
    /// v3 `LootTableOptionalDataV3_ChoiceLimit`.
    pub choice_limit: Option<i32>,
    /// v3 `LootTableOptionalDataV3_DupeLimit`.
    pub dupe_limit: Option<i32>,
    /// v3 `LootTableOptionalDataV3_PriorityChoice.priorityCount`.
    pub priority_count: Option<i32>,
}

/// A loot table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LootTable {
    pub generation: Generation,
    pub archetypes: Vec<TableArchetype>,
}

impl LootTable {
    /// Every item it can drop: the entries' picks and what spawns with
    /// them. May repeat.
    pub fn items(&self) -> impl Iterator<Item = &Guid> + '_ {
        self.archetypes.iter().flat_map(|a| {
            a.archetype.entries.iter().flat_map(|e| {
                e.items
                    .iter()
                    .chain(e.spawn_with.iter().flat_map(|s| &s.items))
            })
        })
    }
}

/// Every loot table of both generations, keyed by its record GUID.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LootTables {
    by_guid: HashMap<Guid, LootTable>,
    /// Item → the tables that can drop it.
    by_item: HashMap<Guid, Vec<Guid>>,
    /// Item → its tags and all their ancestors: what a tag term tests.
    closures: HashMap<Guid, HashSet<Guid>>,
}

impl LootTables {
    /// The empty collection.
    pub fn new() -> Self {
        Self::default()
    }

    /// Read every `LootTable` and `LootTableV3Record` with the archetypes
    /// they name, and resolve each selector against `items` (their
    /// `EntityClassDefinition.tags` under the `tags` tree).
    pub fn build(datacore: &Datacore, items: &sc_items::Items, tags: &Tags) -> Self {
        let store = datacore.records();
        let pools = &store.pools;
        let ecds = &store.records.multi_feature.entity_class_definition;
        // The client's loot item database holds the entity classes tagged
        // `LootGeneration.CanGenerateAsLoot` (or a tag below it).
        let lootable = tags
            .by_name("CanGenerateAsLoot")
            .iter()
            .copied()
            .find(|g| tags.path(g).join("/") == "LootGeneration/CanGenerateAsLoot");
        if lootable.is_none() {
            warn!("no LootGeneration/CanGenerateAsLoot tag: no item can be picked");
        }
        let mut closures: HashMap<Guid, HashSet<Guid>> = HashMap::new();
        for guid in items.guids() {
            let Some(ecd) = ecds.get(guid).and_then(|h| h.get(pools)) else {
                continue;
            };
            let mut closure = HashSet::new();
            for tag in &ecd.tags {
                closure.insert(*tag);
                closure.extend(tags.ancestors(tag).map(|t| t.guid));
            }
            if lootable.is_some_and(|l| closure.contains(&l)) {
                closures.insert(*guid, closure);
            }
        }
        let mut tables = Self {
            closures,
            ..Self::default()
        };
        let reader = Reader {
            datacore,
            store,
            pools,
            v2_filled: HashSet::new(),
            theme_order: HashMap::new(),
            themes: HashMap::new(),
            tag_names: HashMap::new(),
            pickable: Pickable::new(&tables.closures),
        };
        let mut by_guid = HashMap::new();
        for (guid, h) in &store.records.multi_feature.loot_table {
            if let Some(t) = h.get(pools) {
                by_guid.insert(*guid, reader.v2_table(t, &tables));
            }
        }
        for (guid, h) in &store.records.multi_feature.loot_table_v3_record {
            if let Some(LootTableV3_NoRefPtr::LootTableV3(t)) =
                h.get(pools).and_then(|r| r.loot_table.as_ref())
                && let Some(t) = t.get(pools)
            {
                by_guid.insert(*guid, reader.v3_table(t, &tables));
            }
        }
        let mut by_item: HashMap<Guid, Vec<Guid>> = HashMap::new();
        let mut sorted: Vec<(&Guid, &LootTable)> = by_guid.iter().collect();
        sorted.sort_by_key(|(g, _)| g.to_string());
        for (guid, table) in sorted {
            for item in table.items() {
                let list = by_item.entry(*item).or_default();
                if !list.contains(guid) {
                    list.push(*guid);
                }
            }
        }
        info!(
            tables = by_guid.len(),
            items = by_item.len(),
            "loot tables built"
        );
        tables.by_guid = by_guid;
        tables.by_item = by_item;
        tables
    }

    /// The tables that can drop `item` (an entry's pick or a spawn-with;
    /// pool filters not applied).
    pub fn by_item(&self, item: &Guid) -> &[Guid] {
        self.by_item.get(item).map_or(&[], Vec::as_slice)
    }

    /// Whether `term` picks `item`.
    pub fn selects(&self, term: &TagTerm, item: &Guid) -> bool {
        let Some(closure) = self.closures.get(item) else {
            return term.positive.is_empty();
        };
        term.positive.iter().all(|t| closure.contains(t))
            && !term.negative.iter().any(|t| closure.contains(t))
    }

    /// Every item `config` can yield, sorted: the picks of the table it
    /// fills from ([`LootConfig::table_used`]) that its pool filter admits
    /// and, for a v3 table, that pass its secondary layers
    /// ([`layers_admit`](Self::layers_admit)), and what spawns with them
    /// (pool filter only).
    pub fn drops(&self, config: &LootConfig) -> Vec<Guid> {
        let Some(table) = config.table_used(self).and_then(|g| self.by_guid.get(&g)) else {
            return Vec::new();
        };
        let pooled = |i: &Guid| {
            config
                .pool_filter
                .as_ref()
                .is_none_or(|f| self.admits(f, i))
        };
        let layered = |i: &Guid| {
            table.generation == Generation::V2 || self.layers_admit(&config.secondary, i)
        };
        let mut out: Vec<Guid> = Vec::new();
        for entry in table.archetypes.iter().flat_map(|a| &a.archetype.entries) {
            out.extend(entry.items.iter().filter(|i| pooled(i) && layered(i)));
            out.extend(
                entry
                    .spawn_with
                    .iter()
                    .flat_map(|s| &s.items)
                    .filter(|i| pooled(i)),
            );
        }
        out.sort_by_cached_key(Guid::to_string);
        out.dedup();
        out
    }

    /// Whether `item` matches one entry of every layer, but for those an
    /// earlier entry it matches skips ([`SecondaryEntry::ignores`]). An
    /// entry kind not modelled matches everything.
    pub fn layers_admit(&self, layers: &[SecondaryGroup], item: &Guid) -> bool {
        self.admits_path(&layers.iter().collect::<Vec<_>>(), item)
    }

    fn admits_path(&self, layers: &[&SecondaryGroup], item: &Guid) -> bool {
        let Some((layer, rest)) = layers.split_first() else {
            return true;
        };
        // Entries that skip nothing all lead to the same rest.
        let mut plain = false;
        layer.entries.iter().any(|e| {
            let matches = match &e.selector {
                Selector::Tags(term) => self.selects(term, item),
                Selector::Entities(list) => list.contains(item),
                Selector::Other { .. } => true,
            };
            if !matches || (e.ignores.is_empty() && std::mem::replace(&mut plain, true)) {
                return false;
            }
            self.admits_path(&e.remaining(rest), item)
        })
    }

    /// Whether `filter` lets `item` into the pool (see the crate docs).
    /// Filter kinds not modelled let everything through.
    pub fn admits(&self, filter: &PoolFilter, item: &Guid) -> bool {
        match filter {
            PoolFilter::Tags(term) => self.selects(term, item),
            PoolFilter::Sequence(steps) => steps
                .iter()
                .fold(None, |admitted, step| {
                    let pass = self.admits(&step.filter, item);
                    Some(match (admitted, step.mode) {
                        (None, _) => pass,
                        (Some(a), Combine::Cumulative) => a && pass,
                        (Some(a), Combine::Additive) => a || pass,
                    })
                })
                .unwrap_or(true),
            PoolFilter::Other { .. } => true,
        }
    }

    /// What `selector` picks; a tag term's items in the order of `pickable`.
    fn resolve(&self, selector: &Selector, pickable: &Pickable) -> Vec<Guid> {
        match selector {
            Selector::Tags(term) => (pickable.candidates(term).iter())
                .filter(|g| self.selects(term, g))
                .copied()
                .collect(),
            Selector::Entities(list) => list.clone(),
            Selector::Other { .. } => Vec::new(),
        }
    }
}

/// The items a tag term can pick, by tag, so resolving a selector does not
/// test every item. Each list is sorted by GUID text.
#[derive(Default)]
struct Pickable {
    all: Vec<Guid>,
    by_tag: HashMap<Guid, Vec<Guid>>,
}

impl Pickable {
    fn new(closures: &HashMap<Guid, HashSet<Guid>>) -> Self {
        let mut all: Vec<Guid> = closures.keys().copied().collect();
        all.sort_by_cached_key(Guid::to_string);
        let mut by_tag: HashMap<Guid, Vec<Guid>> = HashMap::new();
        for item in &all {
            for tag in &closures[item] {
                by_tag.entry(*tag).or_default().push(*item);
            }
        }
        Self { all, by_tag }
    }

    /// A list that holds everything `term` picks: the items of its rarest
    /// positive tag.
    fn candidates(&self, term: &TagTerm) -> &[Guid] {
        let of = |tag| self.by_tag.get(tag).map_or(&[][..], Vec::as_slice);
        let lists = term.positive.iter().map(of);
        lists.min_by_key(|l| l.len()).unwrap_or(&self.all)
    }
}

impl RecordCollection for LootTables {
    type Item = LootTable;

    fn get(&self, guid: &Guid) -> Option<&LootTable> {
        self.by_guid.get(guid)
    }

    fn len(&self) -> usize {
        self.by_guid.len()
    }

    fn iter(&self) -> impl Iterator<Item = (&Guid, &LootTable)> + '_ {
        self.by_guid.iter()
    }
}

/// How a step of a [`PoolFilter::Sequence`] combines with the pool so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Combine {
    /// Keep only the items the step admits.
    Cumulative,
    /// Add the items the step admits.
    Additive,
}

/// One step of a [`PoolFilter::Sequence`] (`PoolFilterInstance`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilterStep {
    pub name: String,
    pub mode: Combine,
    pub filter: PoolFilter,
}

/// A `PoolFilterRecord`'s filter, with record references followed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PoolFilter {
    /// Items matching a tag term.
    Tags(TagTerm),
    /// Steps applied in order to the whole pool.
    Sequence(Vec<FilterStep>),
    /// A filter kind not modelled (it admits everything).
    Other {
        type_name: String,
        struct_index: u32,
    },
}

/// One loot config of a [`Lootable`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LootConfig {
    /// The v2 table (`lootTable`).
    pub table: Option<Guid>,
    /// The v3 table (`lootTableV3`). The client fills from the v2 table
    /// when it has archetypes, else from this one
    /// ([`table_used`](Self::table_used)); on LIVE 4.10 one config of 3,402
    /// sets both.
    pub table_v3: Option<Guid>,
    /// The `LootThemeRecord`s that apply, each a pool filter and secondary
    /// layers (since 5.0), in the client's order: by category
    /// (`LootGenerationGlobalParams.themeCategoryOrdering`: safety net,
    /// event, rarity, faction, flavour, content type), duplicates removed.
    /// They come from `lootConstraints.themes`, and for a harvestable slot
    /// also from its slot config's and its slot preset's `lootThemes` (not
    /// for a config that fills from its v2 table: the client passes that
    /// one no themes). Already part of [`pool_filter`](Self::pool_filter)
    /// and [`secondary`](Self::secondary).
    #[serde(default)]
    pub themes: Vec<Guid>,
    /// What the pool must pass: the filters of the [`themes`](Self::themes)
    /// and `lootConstraints.poolFilter`, resolved. More than one are the
    /// `Cumulative` steps of one sequence.
    pub pool_filter: Option<PoolFilter>,
    /// The record of `lootConstraints.poolFilter`.
    pub pool_filter_record: Option<Guid>,
    /// `lootConstraints.chanceToGenerate`.
    pub chance_to_generate: f32,
    /// `lootConstraints.totalResultsLimit`; 0 or less: no limit.
    pub total_results_limit: i32,
    /// `lootConstraints.fullnessFactorRange` (min, max): the share of the
    /// container's capacity a fill aims at, drawn uniformly per fill.
    #[serde(default = "full")]
    pub fullness: (f32, f32),
    /// `lootConstraints.advanced.pruningLevel`: below `dynamic`, a result
    /// must fit the container, and a container that reached its target
    /// takes no more.
    #[serde(with = "pruning_serde", default = "pruning_none")]
    pub pruning: ELootPruningLevel,
    /// `lootConstraints.advanced.fullnessMode`: `stopAfterExceed` fills up
    /// to the capacity and stops once past the target, `preventExceed`
    /// never passes the target.
    #[serde(with = "fullness_mode_serde", default = "stop_after_exceed")]
    pub fullness_mode: ELootFullnessMode,
    /// The layers a v3 table's picks go through, in order (see
    /// [`SecondaryGroup`]): those of the [`themes`](Self::themes), then
    /// `lootConstraints.secondaryChoices`. A v2 table does not use them.
    pub secondary: Vec<SecondaryGroup>,
    /// For a harvestable slot, the container entity it spawns
    /// (`harvestableEntityClass`, else its `harvestable` preset's
    /// `entityClass`).
    pub container: Option<Guid>,
    /// For a harvestable slot, the tags it draws its
    /// [`container`](Self::container) with (`geometries[].tag`): each names
    /// a geometry variant of that entity, which brings its own paint. The
    /// same loot box is a medical, weapons or armour box by this tag alone.
    /// Empty for a slot that leaves the entity as its record has it.
    ///
    /// The tag's name is what `Visual::look` in `sc-items-visuals` takes:
    ///
    /// ```no_run
    /// # use sc_loot::RecordCollection;
    /// # fn f(config: &sc_loot::LootConfig, tags: &sc_tags::Tags) {
    /// for tag in config.geometry_tags.iter().filter_map(|t| tags.get(t)) {
    ///     println!("{}", tag.name); // `Armour_Common`
    /// }
    /// # }
    /// ```
    #[serde(default)]
    pub geometry_tags: Vec<Guid>,
    /// For a harvestable slot, how likely it is to be drawn; what a point
    /// spawns is [`Lootable::spawns`].
    #[serde(default)]
    pub slot: Option<SlotWeights>,
    /// For a slot preset, which of its [`Lootable::entries`] the config
    /// belongs to; `None` for its default config and everywhere else.
    #[serde(default)]
    pub entry: Option<usize>,
}

/// A harvestable slot's spawn weights, as authored ([`Lootable::spawns`]
/// turns them into chances).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SlotWeights {
    /// The slot's `relativeProbability`, against the other slots of its
    /// config that a point can spawn.
    pub weight: f32,
    /// Its config's `initialSlotsProbability`: the chance that a point
    /// spawns anything.
    pub initial: f32,
    /// The tags a point may carry for this slot to spawn there, those its
    /// container is attached with (`AttachDef.Tags`): a point tagged
    /// `Mineral` takes no loot box. `None` for a slot of a preset's tagged
    /// config, which spawns at every point the config's tags pick.
    #[serde(default)]
    pub fits: Option<Vec<Guid>>,
}

impl SlotWeights {
    /// Whether a point with these tags can spawn it.
    fn fits(&self, tags: &[Guid]) -> bool {
        (self.fits.as_ref()).is_none_or(|fits| tags.iter().all(|t| fits.contains(t)))
    }
}

/// What a spawn point spawns ([`Lootable::spawns`]).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Spawns {
    /// The entry of the slot preset its tags picked, an index into
    /// [`Lootable::entries`]; `None` for the default config and for a
    /// lootable that is no preset.
    pub entry: Option<usize>,
    /// Every loot container that can stand there, in slot order.
    pub containers: Vec<Spawn>,
}

impl Spawns {
    /// The chance that a loot container stands there.
    pub fn chance(&self) -> f64 {
        self.containers.iter().map(|c| c.chance).sum()
    }
}

/// One loot container of a spawn point.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Spawn {
    /// The container and its loot, an index into [`Lootable::configs`].
    pub config: usize,
    /// The chance that it is the one standing there. A point holds one
    /// container at most.
    pub chance: f64,
}

impl LootConfig {
    /// The tables it names (v2 and v3).
    pub fn tables(&self) -> impl Iterator<Item = Guid> + '_ {
        self.table.into_iter().chain(self.table_v3)
    }

    /// The table the client fills from: the v2 table when it has
    /// archetypes, else the v3 one (client `FUN_143cee260`).
    pub fn table_used(&self, tables: &LootTables) -> Option<Guid> {
        self.table
            .filter(|g| tables.get(g).is_some_and(|t| !t.archetypes.is_empty()))
            .or(self.table_v3)
    }
}

/// What a [`Lootable`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LootableKind {
    /// An `EntityClassDefinition` with a `LootGenerationComponentParams`
    /// (NPC actors, corpses, lootable carryables).
    Entity,
    /// A `SubHarvestableConfigRecord`, or a slot preset
    /// (`SubHarvestableMultiConfigRecord`): one config per slot that has
    /// one. A preset holds those of the `SubHarvestableConfigRecord`s it
    /// names as well, with its own themes added.
    Harvestable,
}

/// A record loot tables are attached to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lootable {
    pub kind: LootableKind,
    /// Its loot configs that name a table.
    pub configs: Vec<LootConfig>,
    /// For a slot preset (`SubHarvestableMultiConfigRecord`), its tagged
    /// configs in record order, without those the client ignores (no tags
    /// or no config). Empty for any other lootable.
    #[serde(default)]
    pub entries: Vec<PresetEntry>,
    /// The slots that spawn something without loot (plants, minerals), each
    /// with its config's entry: they take part in the draw.
    #[serde(default)]
    other_slots: Vec<(Option<usize>, SlotWeights)>,
}

impl Lootable {
    /// What a spawn point of an area with this slot config spawns, by the
    /// point's `tags`
    /// ([`SpawnPoint::tags`](sc_locations::SpawnPoint::tags)).
    /// Its containers are empty for a point that spawns no loot.
    ///
    /// The client rolls the config's
    /// [`initial`](SlotWeights::initial) once per point, then draws one of
    /// the slots that fit there by [`weight`](SlotWeights::weight)
    /// (client 5.0: `HarvestableHelpers::InitialFillSlots`,
    /// `GetRandomValidHarvestableForSlot`, `IsHarvestableValidForSlot`).
    /// That is the first fill; how respawning draws was not read. The client
    /// also scales the first roll by the `slotsProbabilityScale` a location
    /// can carry (`LocationHarvestableHostContextData`), which no record of
    /// LIVE 5.0 and no location of Nyx I does.
    pub fn spawns(&self, tags: &[Guid]) -> Spawns {
        self.draw(self.entry_for(tags), tags)
    }

    /// What the config of one entry spawns at a point with these tags.
    fn draw(&self, entry: Option<usize>, tags: &[Guid]) -> Spawns {
        let fitting = |of: Option<usize>, slot: &SlotWeights| of == entry && slot.fits(tags);
        let slots: Vec<(usize, &SlotWeights)> = (self.configs.iter().enumerate())
            .filter_map(|(i, c)| Some((i, c.slot.as_ref().filter(|s| fitting(c.entry, s))?)))
            .collect();
        let others = self.other_slots.iter().filter(|(of, s)| fitting(*of, s));
        let weight = |s: &SlotWeights| f64::from(s.weight.max(0.0));
        let total: f64 = (slots.iter().map(|(_, s)| weight(s)))
            .chain(others.map(|(_, s)| weight(s)))
            .sum();
        let containers = (slots.into_iter())
            .map(|(config, s)| Spawn {
                config,
                chance: f64::from(s.initial.clamp(0.0, 1.0)) * weight(s) / total,
            })
            .filter(|s| s.chance > 0.0)
            .collect();
        Spawns { entry, containers }
    }

    /// The chance that a config's container stands at a point only it and its
    /// like can be at; 1 for one that is no slot.
    fn chance_of(&self, config: usize) -> f64 {
        let of = &self.configs[config];
        let Some(slot) = &of.slot else { return 1.0 };
        let tags = slot.fits.as_deref().unwrap_or_default();
        let spawns = self.draw(of.entry, tags).containers;
        let own = spawns.iter().find(|s| s.config == config);
        own.map_or(0.0, |s| s.chance)
    }

    /// How often a config's container is the one, where one of the loot
    /// containers of its entry stands.
    fn share(&self, config: usize) -> f64 {
        let weight = |c: &LootConfig| {
            let slot = c.slot.as_ref();
            slot.map_or(1.0, |s| f64::from(s.weight.max(0.0)))
        };
        let of = &self.configs[config];
        let all = self.configs.iter().filter(|c| c.entry == of.entry);
        let total: f64 = all.map(weight).sum();
        if total > 0.0 { weight(of) / total } else { 0.0 }
    }

    /// The entry a tag point with `tags` spawns: of those whose tags the
    /// point all carries (exactly, no ancestors), the one with the most
    /// tags, and the first of several. `None` is the preset's default
    /// config. Read from the client (5.0.205, `FUN_14413dc80` and
    /// `FUN_14411a7d0`).
    pub fn entry_for(&self, tags: &[Guid]) -> Option<usize> {
        let mut best: Option<(usize, usize)> = None;
        for (i, e) in self.entries.iter().enumerate() {
            let n = e.tags.len();
            if n > best.map_or(0, |(_, most)| most) && e.tags.iter().all(|t| tags.contains(t)) {
                best = Some((i, n));
            }
        }
        best.map(|(i, _)| i)
    }
}

/// One tagged config of a slot preset: what the tag points of an area with
/// this preset spawn when they carry its tags.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresetEntry {
    /// Its authored name (`Weapons Rack Sniper Rare`).
    pub name: String,
    /// The tags a point must carry.
    pub tags: Vec<Guid>,
}

/// What a `LootThemeRecord` does to a loot config it applies to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LootTheme {
    /// Its tags: a category (faction, flavour, rarity, event) and more.
    pub tags: Vec<Guid>,
    /// What the pool must pass.
    pub filter: Option<PoolFilter>,
    /// The layers it adds to [`LootConfig::secondary`].
    pub layers: Vec<SecondaryGroup>,
    /// The places of its category tags in the client's order, then a value
    /// past all of them (client `FUN_14415b940`; the sort is stable).
    order: Vec<usize>,
}

/// The loot themes a place gives everything below it
/// (`HierarchicalContextualDataPresetRecord`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LootContext {
    /// The `LootThemeRecord`s it adds.
    pub themes: Vec<Guid>,
    /// The themes of the places around it that it switches off, by theme
    /// tags: any of the terms (`parentThemesToIgnore`).
    pub ignores: Vec<TagTerm>,
}

/// Every record loot tables are attached to, keyed by its GUID (entity,
/// `SubHarvestableConfigRecord` or `SubHarvestableMultiConfigRecord`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Lootables {
    by_guid: HashMap<Guid, Lootable>,
    by_table: HashMap<Guid, Vec<Guid>>,
    #[serde(default)]
    themes: HashMap<Guid, LootTheme>,
    #[serde(default)]
    contexts: HashMap<Guid, LootContext>,
}

impl Lootables {
    /// The empty collection.
    pub fn new() -> Self {
        Self::default()
    }

    /// Read every `LootGenerationComponentParams` on an entity and every
    /// sub-harvestable slot's loot config; `tables` is what the configs
    /// name.
    pub fn build(datacore: &Datacore, tables: &LootTables) -> Self {
        let store = datacore.records();
        let pools = &store.pools;
        let mut reader = Reader {
            datacore,
            store,
            pools,
            v2_filled: tables
                .iter()
                .filter(|(_, t)| t.generation == Generation::V2 && !t.archetypes.is_empty())
                .map(|(g, _)| *g)
                .collect(),
            theme_order: theme_order(store),
            themes: HashMap::new(),
            tag_names: tag_names(store),
            pickable: Pickable::default(),
        };
        let records = &store.records.multi_feature.loot_theme_record;
        reader.themes = (records.keys())
            .filter_map(|guid| Some((*guid, reader.loot_theme(guid)?)))
            .collect();
        let contexts = (store.records.hcdgrouppreset)
            .hierarchical_contextual_data_preset_record
            .iter()
            .filter_map(|(guid, h)| Some((*guid, reader.context(h.get(pools)?)?)))
            .collect();
        let mut by_guid: HashMap<Guid, Lootable> = HashMap::new();
        for (guid, h) in &store.records.multi_feature.entity_class_definition {
            let Some(ecd) = h.get(pools) else { continue };
            let configs: Vec<LootConfig> = ecd
                .components
                .iter()
                .filter_map(|c| match c {
                    DataForgeComponentParamsPtr::LootGenerationComponentParams(h) => h.get(pools),
                    _ => None,
                })
                .filter_map(|p| p.loot_config?.get(pools))
                .map(|c| reader.config(c, None, &[]))
                .filter(|c| c.tables().next().is_some())
                .collect();
            if !configs.is_empty() {
                by_guid.insert(
                    *guid,
                    Lootable {
                        kind: LootableKind::Entity,
                        configs,
                        entries: Vec::new(),
                        other_slots: Vec::new(),
                    },
                );
            }
        }
        let mut harvestable = |guid: &Guid, configs: Vec<LootConfig>, entries, other_slots| {
            if !configs.is_empty() {
                by_guid.insert(
                    *guid,
                    Lootable {
                        kind: LootableKind::Harvestable,
                        configs,
                        entries,
                        other_slots,
                    },
                );
            }
        };
        for (guid, h) in &store.records.multi_feature.sub_harvestable_config_record {
            let Some(config) = h.get(pools).and_then(|r| r.sub_config?.get(pools)) else {
                continue;
            };
            let (loot, others) = reader.slots(config, &[], true);
            let others = others.into_iter().map(|s| (None, s)).collect();
            harvestable(guid, loot, Vec::new(), others);
        }
        // A slot preset's default and tagged configs, inline or a
        // SubHarvestableConfigRecord, under the preset's themes.
        for (guid, h) in &store
            .records
            .harvestable
            .sub_harvestable_multi_config_record
        {
            let Some(multi) = h.get(pools).and_then(|r| r.multi_config?.get(pools)) else {
                continue;
            };
            let mut entries: Vec<PresetEntry> = Vec::new();
            let mut configs: Vec<LootConfig> = Vec::new();
            let mut other_slots: Vec<(Option<usize>, SlotWeights)> = Vec::new();
            if let Some(config) = multi.default_config.as_ref().and_then(|c| reader.single(c)) {
                let (loot, others) = reader.slots(config, &multi.loot_themes, true);
                configs.extend(loot);
                other_slots.extend(others.into_iter().map(|s| (None, s)));
            }
            for tagged in multi.tagged_configs.iter().filter_map(|t| t.get(pools)) {
                let tags = reader.tag_list(tagged.tag_list.as_ref());
                let config = tagged.sub_config.as_ref().and_then(|c| reader.single(c));
                // The client ignores one without tags or a config, too.
                let Some(config) = config.filter(|_| !tags.is_empty()) else {
                    continue;
                };
                let picky = !multi.ignore_attachable_tags_for_tagged_configs;
                let entry = Some(entries.len());
                let (loot, others) = reader.slots(config, &multi.loot_themes, picky);
                configs.extend(loot.into_iter().map(|c| LootConfig { entry, ..c }));
                other_slots.extend(others.into_iter().map(|s| (entry, s)));
                entries.push(PresetEntry {
                    name: tagged.name.trim().to_string(),
                    tags,
                });
            }
            harvestable(guid, configs, entries, other_slots);
        }
        let mut by_table: HashMap<Guid, Vec<Guid>> = HashMap::new();
        let mut sorted: Vec<(&Guid, &Lootable)> = by_guid.iter().collect();
        sorted.sort_by_key(|(g, _)| g.to_string());
        for (guid, lootable) in sorted {
            for table in lootable.configs.iter().flat_map(LootConfig::tables) {
                if tables.get(&table).is_none() {
                    warn!(%guid, %table, "loot config names a table that does not exist");
                }
                let list = by_table.entry(table).or_default();
                if !list.contains(guid) {
                    list.push(*guid);
                }
            }
        }
        info!(lootables = by_guid.len(), "lootables built");
        Self {
            by_guid,
            by_table,
            themes: reader.themes,
            contexts,
        }
    }

    /// What a `LootThemeRecord` does.
    pub fn theme(&self, theme: &Guid) -> Option<&LootTheme> {
        self.themes.get(theme)
    }

    /// The loot themes a `HierarchicalContextualDataPresetRecord` adds; `None`
    /// for one without any.
    pub fn context(&self, preset: &Guid) -> Option<&LootContext> {
        self.contexts.get(preset)
    }

    /// Every context preset that adds loot themes.
    pub fn contexts(&self) -> impl Iterator<Item = (&Guid, &LootContext)> + '_ {
        self.contexts.iter()
    }

    /// The themes that apply below nested places, given their context presets
    /// from the outermost inwards: each place drops those around it that it
    /// ignores, then adds its own (client `FUN_1405d1900`).
    pub fn place_themes(&self, presets: &[Guid]) -> Vec<Guid> {
        let mut out: Vec<Guid> = Vec::new();
        for context in presets.iter().filter_map(|p| self.contexts.get(p)) {
            out.retain(|g| {
                let tags = self.themes.get(g).map_or(&[][..], |t| &t.tags);
                !selects_theme(&context.ignores, tags)
            });
            out.extend(&context.themes);
        }
        let mut seen = HashSet::new();
        out.retain(|g| seen.insert(*g));
        out
    }

    /// `config` where `themes` apply on top of its own
    /// ([`LootPlacement::themes`], [`DropSource::themes`]). One that fills
    /// from its v2 table takes no themes and stays as it is.
    pub fn config_at(
        &self,
        config: &LootConfig,
        themes: &[Guid],
        tables: &LootTables,
    ) -> LootConfig {
        let v2 = config.table.is_some() && config.table_used(tables) == config.table;
        if v2 || themes.iter().all(|t| config.themes.contains(t)) {
            return config.clone();
        }
        let layers = |themes: &[Guid]| -> Vec<SecondaryGroup> {
            let known = themes.iter().filter_map(|g| self.themes.get(g));
            known.flat_map(|t| t.layers.iter().cloned()).collect()
        };
        let own = layers(&config.themes).len();
        let all = sorted_themes(&self.themes, themes.iter().chain(&config.themes));
        let mut filters: Vec<PoolFilter> = (all.iter())
            .filter(|g| !config.themes.contains(g))
            .filter_map(|g| self.themes.get(g)?.filter.clone())
            .collect();
        filters.extend(config.pool_filter.clone());
        let mut secondary = layers(&all);
        secondary.extend(config.secondary.iter().skip(own).cloned());
        LootConfig {
            themes: all,
            pool_filter: all_of(filters),
            secondary,
            ..config.clone()
        }
    }

    /// The lootables whose configs name `table`.
    pub fn by_table(&self, table: &Guid) -> &[Guid] {
        self.by_table.get(table).map_or(&[], Vec::as_slice)
    }
}

impl RecordCollection for Lootables {
    type Item = Lootable;

    fn get(&self, guid: &Guid) -> Option<&Lootable> {
        self.by_guid.get(guid)
    }

    fn len(&self) -> usize {
        self.by_guid.len()
    }

    fn iter(&self) -> impl Iterator<Item = (&Guid, &Lootable)> + '_ {
        self.by_guid.iter()
    }
}

/// Reads the loot structs of one DCB.
struct Reader<'a> {
    datacore: &'a Datacore,
    store: &'a sc_extract::RecordStore,
    pools: &'a DataPools,
    /// The v2 tables with archetypes: a config naming one fills from it.
    v2_filled: HashSet<Guid>,
    /// Theme category tag → its place in the client's order.
    theme_order: HashMap<Guid, usize>,
    /// Every loot theme.
    themes: HashMap<Guid, LootTheme>,
    /// Every tag by its name; empty where no slots are read.
    tag_names: HashMap<&'a str, Vec<Guid>>,
    /// What the table selectors pick from; empty where only configs are read.
    pickable: Pickable,
}

/// The tags by their name.
fn tag_names(store: &sc_extract::RecordStore) -> HashMap<&str, Vec<Guid>> {
    let mut out: HashMap<&str, Vec<Guid>> = HashMap::new();
    for (guid, tag) in &store.records.multi_feature.tag {
        if let Some(tag) = tag.get(&store.pools) {
            out.entry(tag.tag_name.as_str()).or_default().push(*guid);
        }
    }
    out
}

/// `themes` without duplicates, in the client's order.
fn sorted_themes<'a>(
    known: &HashMap<Guid, LootTheme>,
    themes: impl Iterator<Item = &'a Guid>,
) -> Vec<Guid> {
    let mut seen = HashSet::new();
    let mut out: Vec<Guid> = themes.filter(|g| seen.insert(**g)).copied().collect();
    let last = [usize::MAX];
    out.sort_by_key(|g| known.get(g).map_or(&last[..], |t| t.order.as_slice()));
    out
}

/// `LootGenerationGlobalParams.themeCategoryOrdering`.
fn theme_order(store: &sc_extract::RecordStore) -> HashMap<Guid, usize> {
    let params = &store.records.lootgeneration.loot_generation_global_params;
    params
        .values()
        .filter_map(|h| {
            h.get(&store.pools)?
                .theme_category_ordering?
                .get(&store.pools)
        })
        .flat_map(|list| list.tags.iter().enumerate().map(|(i, g)| (*g, i)))
        .collect()
}

/// Record references a pool filter may follow before giving up (a filter
/// naming itself).
const MAX_FILTER_DEPTH: usize = 8;

impl Reader<'_> {
    fn term(&self, h: Option<Handle<TagsDNFTerm>>) -> TagTerm {
        h.and_then(|h| h.get(self.pools))
            .map(|t| TagTerm {
                positive: t.positive_tags.clone(),
                negative: t.negative_tags.clone(),
            })
            .unwrap_or_default()
    }

    fn entity_list(&self, list: Option<&EntityClassList_BasePtr>) -> Selector {
        match list {
            Some(EntityClassList_BasePtr::EntityClassList_Manual(h)) => Selector::Entities(
                h.get(self.pools)
                    .map(|m| m.entity_classes.clone())
                    .unwrap_or_default(),
            ),
            Some(EntityClassList_BasePtr::Unknown { struct_index, .. }) => Selector::Other {
                type_name: format!("struct#{struct_index}"),
                struct_index: *struct_index,
            },
            other => Selector::Other {
                type_name: format!("{:?}", other.map(std::mem::discriminant)),
                struct_index: 0,
            },
        }
    }

    fn range(&self, q: Option<&QuantityRange_BasePtr>) -> Option<(i32, i32)> {
        match q? {
            QuantityRange_BasePtr::QuantityRange_Linear(h) => {
                h.get(self.pools).map(|r| (r.min, r.max))
            }
            _ => None,
        }
    }

    fn v2_table(&self, t: &dcb::LootTable, tables: &LootTables) -> LootTable {
        let archetypes = t
            .loot_archetypes
            .iter()
            .filter_map(|h| h.get(self.pools))
            .map(|w| TableArchetype {
                name: String::new(),
                weight: w.weight,
                archetype: w
                    .archetype
                    .map(|g| self.v2_archetype(g, tables))
                    .unwrap_or_default(),
                results: w
                    .number_of_results_constraints
                    .and_then(|h| h.get(self.pools))
                    .map(|n| (n.min_results, n.max_results)),
                chance_to_exist: None,
                choice_limit: None,
                dupe_limit: None,
                priority_count: None,
            })
            .collect();
        LootTable {
            generation: Generation::V2,
            archetypes,
        }
    }

    fn v2_archetype(&self, guid: Guid, tables: &LootTables) -> Archetype {
        let Some(a) = self
            .store
            .records
            .multi_feature
            .loot_archetype
            .get(&guid)
            .and_then(|h| h.get(self.pools))
        else {
            debug!(%guid, "v2 loot archetype not found");
            return Archetype {
                record: Some(guid),
                ..Archetype::default()
            };
        };
        let excluded: Vec<Guid> = a
            .excluded_tags
            .and_then(|t| t.get(self.pools))
            .map(|t| t.tags.clone())
            .unwrap_or_default();
        let entries = a
            .primary_or_group
            .and_then(|g| g.get(self.pools))
            .iter()
            .flat_map(|g| &g.entries)
            .filter_map(|h| h.get(self.pools))
            .map(|e| {
                let extra = self.term(e.additional_tags);
                let term = TagTerm {
                    positive: e.tag.into_iter().chain(extra.positive).collect(),
                    negative: excluded.iter().copied().chain(extra.negative).collect(),
                };
                let selector = Selector::Tags(term);
                let stack = e.optional_data.iter().find_map(|d| match d {
                    EntryOptionalData_BasePtr::EntryOptionalData_StackSize(h) => {
                        h.get(self.pools).map(|s| (s.min, s.max))
                    }
                    _ => None,
                });
                LootEntry {
                    name: e.name.clone(),
                    weight: e.weight,
                    items: tables.resolve(&selector, &self.pickable),
                    selector,
                    stack,
                    spawn_with: Vec::new(),
                }
            })
            .collect();
        let secondary: Vec<SecondaryGroup> = a
            .secondary_or_groups
            .iter()
            .filter_map(|h| h.get(self.pools))
            .map(|g| SecondaryGroup {
                name: g.group_name.clone(),
                theme_tags: Vec::new(),
                entries: g
                    .entries
                    .iter()
                    .filter_map(|h| h.get(self.pools))
                    .map(|e| {
                        let selector = Selector::Tags(TagTerm {
                            positive: e.tag.into_iter().collect(),
                            negative: Vec::new(),
                        });
                        SecondaryEntry {
                            name: String::new(),
                            weight: e.weight,
                            selector,
                            ignores: Vec::new(),
                        }
                    })
                    .collect(),
            })
            .collect();
        // The client intersects each entry's picks with every secondary
        // group: an item stays only if it matches one of the group's entries
        // (`GetLootSubsetHelperForArchetype` -> `LootSubsetHelper::
        // IntersectWith`).
        let mut entries: Vec<LootEntry> = entries;
        for group in &secondary {
            let allowed: HashSet<Guid> = group
                .entries
                .iter()
                .flat_map(|e| tables.resolve(&e.selector, &self.pickable))
                .collect();
            for e in &mut entries {
                e.items.retain(|i| allowed.contains(i));
            }
        }
        Archetype {
            record: Some(guid),
            entries,
            secondary,
        }
    }

    fn v3_table(&self, t: &LootTableV3, tables: &LootTables) -> LootTable {
        let archetypes = t
            .loot_archetypes
            .iter()
            .filter_map(|h| h.get(self.pools))
            .map(|e| {
                let mut a = TableArchetype {
                    name: e.name.clone(),
                    weight: e.weight,
                    archetype: self.v3_archetype(e.archetype.as_ref(), tables),
                    results: None,
                    chance_to_exist: None,
                    choice_limit: None,
                    dupe_limit: None,
                    priority_count: None,
                };
                for d in &e.optional_data {
                    use LootTableOptionalDataV3_BasePtr as D;
                    match d {
                        D::LootTableOptionalDataV3_ChanceToExist(h) => {
                            a.chance_to_exist = h.get(self.pools).map(|d| d.chance_to_exist);
                        }
                        D::LootTableOptionalDataV3_ChoiceLimit(h) => {
                            a.choice_limit = h.get(self.pools).map(|d| d.choice_limit);
                        }
                        D::LootTableOptionalDataV3_DupeLimit(h) => {
                            a.dupe_limit = h.get(self.pools).map(|d| d.dupe_limit);
                        }
                        D::LootTableOptionalDataV3_PriorityChoice(h) => {
                            a.priority_count = h.get(self.pools).map(|d| d.priority_count);
                        }
                        _ => {}
                    }
                }
                a
            })
            .collect();
        LootTable {
            generation: Generation::V3,
            archetypes,
        }
    }

    fn v3_archetype(&self, a: Option<&LootArchetypeV3_BasePtr>, tables: &LootTables) -> Archetype {
        let (record, inline) = match a {
            Some(LootArchetypeV3_BasePtr::LootArchetypeV3(h)) => (None, Some(*h)),
            Some(LootArchetypeV3_BasePtr::LootArchetypeV3_RecordRef(h)) => {
                let guid = h.get(self.pools).and_then(|r| r.loot_archetype_record);
                let inline = guid
                    .and_then(|g| {
                        self.store
                            .records
                            .multi_feature
                            .loot_archetype_v3_record
                            .get(&g)
                    })
                    .and_then(|h| h.get(self.pools))
                    .and_then(|r| match r.loot_archetype.as_ref()? {
                        LootArchetypeV3_NoRefPtr::LootArchetypeV3(h) => Some(*h),
                        _ => None,
                    });
                (guid, inline)
            }
            _ => (None, None),
        };
        let entries = inline
            .and_then(|h| h.get(self.pools))
            .iter()
            .flat_map(|a| &a.entries)
            .filter_map(|h| h.get(self.pools))
            .map(|e| {
                let selector = self.v3_selector(e.selector.as_ref());
                let mut entry = LootEntry {
                    name: e.name.clone(),
                    weight: e.weight,
                    items: tables.resolve(&selector, &self.pickable),
                    selector,
                    stack: None,
                    spawn_with: Vec::new(),
                };
                for d in &e.optional_data {
                    match d {
                        ArchetypeOptionalDataV3_BasePtr::ArchetypeOptionalDataV3_StackSize(h) => {
                            entry.stack = h
                                .get(self.pools)
                                .and_then(|s| self.range(s.stack_size.as_ref()));
                        }
                        ArchetypeOptionalDataV3_BasePtr::ArchetypeOptionalDataV3_SpawnWith(h) => {
                            let Some(s) = h.get(self.pools) else { continue };
                            let selector = match s.selector.as_ref() {
                                Some(SpawnWithV3Selector_BasePtr::SpawnWithV3Selector_Tags(t)) => {
                                    Selector::Tags(
                                        self.term(t.get(self.pools).and_then(|t| t.tags)),
                                    )
                                }
                                Some(SpawnWithV3Selector_BasePtr::Unknown {
                                    struct_index, ..
                                }) => Selector::Other {
                                    type_name: format!("struct#{struct_index}"),
                                    struct_index: *struct_index,
                                },
                                _ => Selector::Other {
                                    type_name: "SpawnWithV3Selector".into(),
                                    struct_index: 0,
                                },
                            };
                            entry.spawn_with.push(SpawnWith {
                                name: s.name.clone(),
                                chance: s.chance_to_spawn_with,
                                amount: self.range(s.amount_to_spawn.as_ref()),
                                items: tables.resolve(&selector, &self.pickable),
                                selector,
                            });
                        }
                        _ => {}
                    }
                }
                entry
            })
            .collect();
        Archetype {
            record,
            entries,
            secondary: Vec::new(),
        }
    }

    fn v3_selector(&self, s: Option<&LootArchetypeV3Selector_BasePtr>) -> Selector {
        match s {
            Some(LootArchetypeV3Selector_BasePtr::LootArchetypeV3Selector_Tags(h)) => {
                Selector::Tags(self.term(h.get(self.pools).and_then(|t| t.tags)))
            }
            Some(LootArchetypeV3Selector_BasePtr::LootArchetypeV3Selector_EntityClasses(h)) => {
                self.entity_list(h.get(self.pools).and_then(|e| e.entity_classes.as_ref()))
            }
            Some(LootArchetypeV3Selector_BasePtr::Unknown { struct_index, .. }) => {
                Selector::Other {
                    type_name: format!("struct#{struct_index}"),
                    struct_index: *struct_index,
                }
            }
            _ => Selector::Other {
                type_name: "LootArchetypeV3Selector".into(),
                struct_index: 0,
            },
        }
    }

    /// A loot config; `context` holds the themes set around it (its slot
    /// config's and its slot preset's).
    fn config(&self, c: &dcb::LootConfig, container: Option<Guid>, context: &[Guid]) -> LootConfig {
        let constraints = c.loot_constraints.and_then(|h| h.get(self.pools));
        let pool_filter_record = constraints.and_then(|k| k.pool_filter);
        let advanced = constraints
            .and_then(|k| k.advanced)
            .and_then(|h| h.get(self.pools));
        let mut themes = constraints.map(|k| k.themes.clone()).unwrap_or_default();
        if !c.loot_table.is_some_and(|t| self.v2_filled.contains(&t)) {
            themes.extend(context);
        }
        let themes = sorted_themes(&self.themes, themes.iter());
        let mut filters: Vec<PoolFilter> = Vec::new();
        let mut secondary: Vec<SecondaryGroup> = Vec::new();
        for guid in &themes {
            let Some(theme) = self.themes.get(guid) else {
                warn!(%guid, "loot theme not read");
                continue;
            };
            filters.extend(theme.filter.clone());
            secondary.extend(theme.layers.iter().cloned());
        }
        filters.extend(pool_filter_record.and_then(|g| self.filter_record(g, 0)));
        secondary.extend(
            constraints
                .and_then(|k| k.secondary_choices.as_ref())
                .and_then(|c| self.secondary_choices(c)),
        );
        LootConfig {
            table: c.loot_table,
            table_v3: c.loot_table_v3,
            themes,
            pool_filter: all_of(filters),
            pool_filter_record,
            chance_to_generate: constraints.map_or(1.0, |k| k.chance_to_generate),
            total_results_limit: constraints.map_or(0, |k| k.total_results_limit),
            fullness: constraints
                .and_then(|k| k.fullness_factor_range)
                .and_then(|h| h.get(self.pools))
                .map_or((1.0, 1.0), |r| (r.min, r.max)),
            pruning: advanced.map_or(ELootPruningLevel::none, |a| a.pruning_level.clone()),
            fullness_mode: advanced.map_or(ELootFullnessMode::stopAfterExceed, |a| {
                a.fullness_mode.clone()
            }),
            secondary,
            container,
            geometry_tags: Vec::new(),
            slot: None,
            entry: None,
        }
    }

    fn loot_theme(&self, guid: &Guid) -> Option<LootTheme> {
        let theme = self.theme(guid)?;
        let steps = theme
            .pool_filters
            .and_then(|h| h.get(self.pools))
            .map(|q| self.filter_steps(q, 0))
            .unwrap_or_default();
        let tags = self.theme_tags(theme).to_vec();
        let mut order: Vec<usize> = (tags.iter())
            .filter_map(|t| self.theme_order.get(t).copied())
            .collect();
        order.push(usize::MAX);
        order.sort_unstable();
        Some(LootTheme {
            filter: (!steps.is_empty()).then_some(PoolFilter::Sequence(steps)),
            layers: self.theme_layers(guid, theme),
            tags,
            order,
        })
    }

    /// The loot part of a place's contextual data.
    fn context(&self, preset: &HierarchicalContextualDataPresetRecord) -> Option<LootContext> {
        let loot = preset.hcds.iter().find_map(|d| match d {
            HierarchicalContextualDataPtr::LocationLootGenerationContextData(h) => {
                h.get(self.pools)
            }
            _ => None,
        })?;
        Some(LootContext {
            themes: loot.themes.clone(),
            ignores: (loot.parent_themes_to_ignore.as_ref())
                .and_then(|s| self.theme_terms(s))
                .unwrap_or_default(),
        })
    }

    /// A slot preset's config, inline or by reference.
    fn single(&self, c: &SubHarvestableConfigSingleBasePtr) -> Option<&SubHarvestableConfig> {
        match c {
            SubHarvestableConfigSingleBasePtr::SubHarvestableConfigSingleManual(h) => {
                h.get(self.pools)?.sub_config_manual?.get(self.pools)
            }
            SubHarvestableConfigSingleBasePtr::SubHarvestableConfigSingleRef(h) => self
                .store
                .records
                .multi_feature
                .sub_harvestable_config_record
                .get(&h.get(self.pools)?.sub_config_ref?)?
                .get(self.pools)?
                .sub_config?
                .get(self.pools),
            _ => None,
        }
    }

    fn tag_list(&self, list: Option<&HarvestableTagListBasePtr>) -> Vec<Guid> {
        match list {
            Some(HarvestableTagListBasePtr::HarvestableTagListTagEditor(h)) => {
                h.get(self.pools).map_or_else(Vec::new, |l| l.tags.clone())
            }
            _ => Vec::new(),
        }
    }

    /// The loot configs of a sub-harvestable config's slots that name a
    /// table, and the weights of its other slots. When `picky`, a slot only
    /// spawns at points whose tags its entity is attached with.
    fn slots(
        &self,
        config: &SubHarvestableConfig,
        preset: &[Guid],
        picky: bool,
    ) -> (Vec<LootConfig>, Vec<SlotWeights>) {
        let context: Vec<Guid> = [preset, &config.loot_themes].concat();
        let (mut loot, mut others) = (Vec::new(), Vec::new());
        for slot in config.sub_harvestables.iter() {
            let Some(slot) = slot.get(self.pools) else {
                continue;
            };
            let container = slot.harvestable_entity_class.or_else(|| {
                let presets = &self.store.records.multi_feature.harvestable_preset;
                presets
                    .get(&slot.harvestable?)?
                    .get(self.pools)?
                    .entity_class
            });
            // Without an entity, or one that can be attached where its tags
            // are asked for, it spawns nowhere.
            let Some(entity) = container else { continue };
            let fits = picky.then(|| self.attach_tags(&entity));
            if fits == Some(None) {
                continue;
            }
            let weights = SlotWeights {
                weight: slot.relative_probability,
                initial: config.initial_slots_probability,
                fits: fits.flatten(),
            };
            let own = (slot.loot_config.and_then(|c| c.get(self.pools)))
                .map(|c| self.config(c, container, &context))
                .filter(|c| c.tables().next().is_some());
            let Some(own) = own else {
                others.push(weights);
                continue;
            };
            loot.push(LootConfig {
                geometry_tags: (slot.geometries.iter())
                    .filter_map(|g| g.get(self.pools)?.tag)
                    .collect(),
                slot: Some(weights),
                ..own
            });
        }
        (loot, others)
    }

    /// The tags an entity is attached with; `None` for one that cannot be.
    /// They are written as names (`LootableContainer`) and the client
    /// compares those with the names of a point's tags, so there is no typed
    /// link: this returns every tag that has one of the names.
    fn attach_tags(&self, entity: &Guid) -> Option<Vec<Guid>> {
        let records = &self.store.records.multi_feature;
        let entity = records
            .entity_class_definition
            .get(entity)?
            .get(self.pools)?;
        let names = entity.components.iter().find_map(|c| match c {
            DataForgeComponentParamsPtr::SAttachableComponentParams(h) => {
                Some(&h.get(self.pools)?.attach_def?.get(self.pools)?.tags)
            }
            _ => None,
        })?;
        let tags = names.split_whitespace();
        Some(tags.flat_map(|n| self.tags_named(n)).copied().collect())
    }

    fn tags_named(&self, name: &str) -> &[Guid] {
        self.tag_names.get(name).map_or(&[], Vec::as_slice)
    }

    fn filter_record(&self, guid: Guid, depth: usize) -> Option<PoolFilter> {
        if depth >= MAX_FILTER_DEPTH {
            warn!(%guid, "pool filter references nest too deep");
            return None;
        }
        let record = self
            .store
            .records
            .multi_feature
            .pool_filter_record
            .get(&guid)?
            .get(self.pools)?;
        match record.filter.as_ref()? {
            PoolFilter_NoRefPtr::PoolFilter_Tags(h) => Some(PoolFilter::Tags(
                self.term(h.get(self.pools).and_then(|t| t.tag_filter)),
            )),
            PoolFilter_NoRefPtr::PoolFilter_Sequence(h) => Some(PoolFilter::Sequence(
                self.filter_steps(h.get(self.pools)?, depth),
            )),
            PoolFilter_NoRefPtr::Unknown { struct_index, .. } => Some(PoolFilter::Other {
                type_name: format!("struct#{struct_index}"),
                struct_index: *struct_index,
            }),
            _ => Some(PoolFilter::Other {
                type_name: "PoolFilter".into(),
                struct_index: 0,
            }),
        }
    }

    fn filter_steps(&self, sequence: &PoolFilter_Sequence, depth: usize) -> Vec<FilterStep> {
        sequence
            .filters
            .iter()
            .filter_map(|i| i.get(self.pools))
            .filter_map(|i| {
                let mode = match i.mode {
                    EPoolFilterCombineMode::Cumulative => Combine::Cumulative,
                    EPoolFilterCombineMode::Additive => Combine::Additive,
                    EPoolFilterCombineMode::Unrecognized(ref s) => {
                        warn!(mode = s, "unknown pool filter combine mode");
                        return None;
                    }
                };
                let filter = match i.filter.as_ref()? {
                    PoolFilter_BasePtr::PoolFilter_Tags(h) => {
                        PoolFilter::Tags(self.term(h.get(self.pools).and_then(|t| t.tag_filter)))
                    }
                    PoolFilter_BasePtr::PoolFilter_RecordRef(h) => {
                        self.filter_record(h.get(self.pools)?.filter_record?, depth + 1)?
                    }
                    PoolFilter_BasePtr::Unknown { struct_index, .. } => PoolFilter::Other {
                        type_name: format!("struct#{struct_index}"),
                        struct_index: *struct_index,
                    },
                    _ => PoolFilter::Other {
                        type_name: "PoolFilter".into(),
                        struct_index: 0,
                    },
                };
                Some(FilterStep {
                    name: i.name.trim().to_string(),
                    mode,
                    filter,
                })
            })
            .collect()
    }

    fn theme(&self, guid: &Guid) -> Option<&LootTheme_Manual> {
        let record = self
            .store
            .records
            .multi_feature
            .loot_theme_record
            .get(guid)?
            .get(self.pools)?;
        match record.theme.as_ref()? {
            LootTheme_NoRefPtr::LootTheme_Manual(h) => h.get(self.pools),
            _ => None,
        }
    }

    fn theme_tags(&self, theme: &LootTheme_Manual) -> &[Guid] {
        let list = theme.tags.and_then(|t| t.get(self.pools));
        list.map_or(&[], |l| l.tags.as_slice())
    }

    /// The themes an entry's modifier switches off.
    fn ignores(&self, modifier: &LootSubThemeModifier_BasePtr) -> Option<Vec<TagTerm>> {
        let LootSubThemeModifier_BasePtr::LootSubThemeModifier_Ignore(h) = modifier else {
            return None;
        };
        self.theme_terms(h.get(self.pools)?.themes_to_ignore.as_ref()?)
    }

    fn theme_terms(&self, selector: &LootThemeSelector_BasePtr) -> Option<Vec<TagTerm>> {
        let LootThemeSelector_BasePtr::LootThemeSelector_Tags(h) = selector else {
            return None;
        };
        let terms = &h.get(self.pools)?.tags?.get(self.pools)?.terms;
        Some(terms.iter().map(|t| self.term(Some(*t))).collect())
    }

    /// A theme's layers; one without a name of its own takes the theme's.
    fn theme_layers(&self, guid: &Guid, theme: &LootTheme_Manual) -> Vec<SecondaryGroup> {
        theme
            .secondary_choices
            .iter()
            .filter_map(|l| {
                let LootV3SecondaryChoiceLayer_BasePtr::LootV3SecondaryChoicesLayer(h) = l else {
                    warn!(%guid, "loot theme layer of an unknown kind skipped");
                    return None;
                };
                let layer = h.get(self.pools)?;
                let name = match layer.name.trim() {
                    "" => self.record_name(guid),
                    name => name.to_string(),
                };
                Some(SecondaryGroup {
                    theme_tags: self.theme_tags(theme).to_vec(),
                    ..self.layer(name, &layer.choices)
                })
            })
            .collect()
    }

    fn secondary_choices(
        &self,
        s: &LootV3SecondaryChoicesRecordRef_BasePtr,
    ) -> Option<SecondaryGroup> {
        let LootV3SecondaryChoicesRecordRef_BasePtr::LootV3SecondaryChoicesRecordRef_SingleLayer(h) =
            s
        else {
            warn!("secondary choices of an unknown kind skipped");
            return None;
        };
        let guid = h.get(self.pools)?.single_layer_record?;
        let layer = self
            .store
            .records
            .multi_feature
            .loot_v3_secondary_choices_single_layer_record
            .get(&guid)?
            .get(self.pools)?;
        Some(self.layer(self.record_name(&guid), &layer.choices))
    }

    fn record_name(&self, guid: &Guid) -> String {
        self.datacore
            .db()
            .record(guid)
            .and_then(|r| r.name())
            .map(|n| n.split_once('.').map_or(n, |(_, n)| n).to_string())
            .unwrap_or_default()
    }

    fn layer(
        &self,
        name: String,
        choices: &[Handle<LootV3SecondaryChoiceEntry>],
    ) -> SecondaryGroup {
        let entries = choices
            .iter()
            .filter_map(|h| h.get(self.pools))
            .map(|c| {
                let ignores = c.sub_theme_modifier.as_ref().map_or_else(Vec::new, |m| {
                    self.ignores(m).unwrap_or_else(|| {
                        warn!(layer = name, entry = c.name, "unknown sub-theme modifier");
                        Vec::new()
                    })
                });
                let selector = match c.selector.as_ref() {
                    Some(
                        LootV3SecondaryChoiceEntrySelector_BasePtr::LootV3SecondaryChoiceEntrySelector_Tags(h),
                    ) => Selector::Tags(self.term(h.get(self.pools).and_then(|t| t.tags))),
                    _ => Selector::Other {
                        type_name: "LootV3SecondaryChoiceEntrySelector".into(),
                        struct_index: 0,
                    },
                };
                SecondaryEntry {
                    name: c.name.clone(),
                    weight: c.weight,
                    selector,
                    ignores,
                }
            })
            .collect();
        SecondaryGroup {
            name,
            entries,
            theme_tags: Vec::new(),
        }
    }
}

/// One filter that admits what every one of `filters` admits.
fn all_of(mut filters: Vec<PoolFilter>) -> Option<PoolFilter> {
    if filters.len() < 2 {
        return filters.pop();
    }
    Some(PoolFilter::Sequence(
        filters
            .into_iter()
            .map(|filter| FilterStep {
                name: String::new(),
                mode: Combine::Cumulative,
                filter,
            })
            .collect(),
    ))
}

fn full() -> (f32, f32) {
    (1.0, 1.0)
}

fn pruning_none() -> ELootPruningLevel {
    ELootPruningLevel::none
}

fn stop_after_exceed() -> ELootFullnessMode {
    ELootFullnessMode::stopAfterExceed
}

/// `serde` adapter: the DCB string.
mod pruning_serde {
    use sc_extract::generated::ELootPruningLevel;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &ELootPruningLevel, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(v.as_dcb_str())
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<ELootPruningLevel, D::Error> {
        Ok(ELootPruningLevel::from_dcb_str(&String::deserialize(d)?))
    }
}

/// `serde` adapter: the DCB string.
mod fullness_mode_serde {
    use sc_extract::generated::ELootFullnessMode;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &ELootFullnessMode, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(v.as_dcb_str())
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<ELootFullnessMode, D::Error> {
        Ok(ELootFullnessMode::from_dcb_str(&String::deserialize(d)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "11111111-1111-1111-1111-111111111111";
    const B: &str = "22222222-2222-2222-2222-222222222222";
    const ITEM: &str = "33333333-3333-3333-3333-333333333333";

    fn guid(s: &str) -> Guid {
        s.parse().unwrap()
    }

    /// A config that fills nothing.
    pub(crate) fn config() -> LootConfig {
        LootConfig {
            table: None,
            table_v3: None,
            themes: Vec::new(),
            pool_filter: None,
            pool_filter_record: None,
            chance_to_generate: 1.0,
            total_results_limit: 0,
            fullness: full(),
            pruning: pruning_none(),
            fullness_mode: stop_after_exceed(),
            secondary: Vec::new(),
            container: None,
            geometry_tags: Vec::new(),
            slot: None,
            entry: None,
        }
    }

    /// An item tagged `A` only.
    fn tables() -> LootTables {
        LootTables {
            closures: HashMap::from([(guid(ITEM), [guid(A)].into_iter().collect())]),
            ..Default::default()
        }
    }

    fn needs(tag: &str) -> PoolFilter {
        PoolFilter::Tags(TagTerm {
            positive: vec![guid(tag)],
            negative: Vec::new(),
        })
    }

    fn sequence(steps: &[(Combine, &str)]) -> PoolFilter {
        let step = |(mode, tag): &(Combine, &str)| FilterStep {
            name: String::new(),
            mode: *mode,
            filter: needs(tag),
        };
        PoolFilter::Sequence(steps.iter().map(step).collect())
    }

    #[test]
    fn a_sequence_starts_with_its_first_step() {
        let t = tables();
        let admits = |f: &PoolFilter| t.admits(f, &guid(ITEM));
        assert!(!admits(&sequence(&[(Combine::Additive, B)])));
        assert!(admits(&sequence(&[
            (Combine::Cumulative, B),
            (Combine::Additive, A)
        ])));
        assert!(!admits(&sequence(&[
            (Combine::Additive, A),
            (Combine::Cumulative, B)
        ])));
        assert!(admits(&PoolFilter::Sequence(Vec::new())));
    }

    /// The entry with the most tags wins, the first of several; a point
    /// missing a tag of every entry gets the default config.
    /// A location ignoring its sector's faction keeps the event around it;
    /// its themes join a config's in order, before the config's own layers.
    #[test]
    fn a_place_replaces_the_themes_it_ignores() {
        let id = |n: u8| guid(&format!("{n:08x}-0000-0000-0000-000000000000"));
        let (faction, event) = (id(1), id(2));
        let layer = |name: &str| SecondaryGroup {
            name: name.into(),
            entries: Vec::new(),
            theme_tags: Vec::new(),
        };
        let theme = |tag: Guid, order: usize| LootTheme {
            tags: vec![tag],
            filter: Some(needs(A)),
            layers: vec![layer(&order.to_string())],
            order: vec![order, usize::MAX],
        };
        let (shubin, rayari, xmas, rare) = (id(11), id(12), id(13), id(14));
        let mut l = Lootables::new();
        l.themes = HashMap::from([
            (shubin, theme(faction, 3)),
            (rayari, theme(faction, 3)),
            (xmas, theme(event, 1)),
            (rare, theme(id(3), 2)),
        ]);
        let context = |themes: &[Guid]| LootContext {
            themes: themes.to_vec(),
            ignores: vec![TagTerm {
                positive: vec![faction],
                negative: Vec::new(),
            }],
        };
        let (sector, location) = (id(21), id(22));
        l.contexts = HashMap::from([
            (sector, context(&[shubin, xmas])),
            (location, context(&[rayari])),
        ]);
        assert_eq!(l.place_themes(&[sector]), [shubin, xmas]);
        assert_eq!(l.place_themes(&[sector, location]), [xmas, rayari]);

        let config = LootConfig {
            themes: vec![rare],
            pool_filter: Some(needs(B)),
            secondary: vec![layer("2"), layer("own")],
            ..config()
        };
        let at = l.config_at(&config, &[rayari, xmas], &tables());
        assert_eq!(at.themes, [xmas, rare, rayari]);
        let names: Vec<&str> = at.secondary.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["1", "2", "3", "own"]);
        assert_ne!(at.pool_filter, config.pool_filter);
        assert_eq!(l.config_at(&config, &[], &tables()), config);
    }

    #[test]
    fn a_point_picks_the_most_specific_entry() {
        let entry = |tags: &[&str]| PresetEntry {
            name: String::new(),
            tags: tags.iter().map(|t| guid(t)).collect(),
        };
        let preset = Lootable {
            kind: LootableKind::Harvestable,
            configs: Vec::new(),
            entries: vec![entry(&[A]), entry(&[A, B]), entry(&[B, A])],
            other_slots: Vec::new(),
        };
        assert_eq!(preset.entry_for(&[guid(A), guid(ITEM)]), Some(0));
        assert_eq!(preset.entry_for(&[guid(B), guid(A)]), Some(1));
        assert_eq!(preset.entry_for(&[guid(B)]), None);
        assert_eq!(preset.entry_for(&[]), None);
    }

    /// A point draws among the slots that fit its tags, one without loot
    /// included.
    #[test]
    fn a_point_draws_one_of_the_slots_that_fit() {
        let weights = |weight, fits: &str| SlotWeights {
            weight,
            initial: 0.5,
            fits: Some(vec![guid(fits)]),
        };
        let slot = |weight, fits| LootConfig {
            slot: Some(weights(weight, fits)),
            ..config()
        };
        let plain = Lootable {
            kind: LootableKind::Harvestable,
            configs: vec![slot(1.0, A), slot(2.0, A), slot(0.0, A)],
            entries: Vec::new(),
            other_slots: vec![(None, weights(1.0, B)), (Some(0), weights(9.0, A))],
        };
        let at = |tags: &[&str]| -> Vec<(usize, f64)> {
            let tags: Vec<Guid> = tags.iter().map(|t| guid(t)).collect();
            let spawns = plain.spawns(&tags).containers;
            spawns.iter().map(|s| (s.config, s.chance)).collect()
        };
        assert_eq!(at(&[A]), [(0, 0.5 / 3.0), (1, 1.0 / 3.0)]);
        assert_eq!(at(&[]), [(0, 0.125), (1, 0.25)]);
        assert_eq!(at(&[B]), []);
        assert_eq!(at(&[A, B]), []);
        assert_eq!(plain.spawns(&[guid(A)]).chance(), 0.5);
        assert_eq!(plain.share(1), 2.0 / 3.0);
    }

    #[test]
    fn every_filter_of_a_config_must_pass() {
        let t = tables();
        assert_eq!(all_of(Vec::new()), None);
        assert_eq!(all_of(vec![needs(A)]), Some(needs(A)));
        let both = all_of(vec![needs(A), needs(B)]).unwrap();
        assert!(!t.admits(&both, &guid(ITEM)));
        let same = all_of(vec![needs(A), needs(A)]).unwrap();
        assert!(t.admits(&same, &guid(ITEM)));
    }
}
