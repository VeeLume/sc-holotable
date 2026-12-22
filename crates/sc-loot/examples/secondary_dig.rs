//! What a lootable's v3 secondary layers do to the items its table picks,
//! if a layer keeps only the items one of its entries matches (client
//! `MakeArchetypeDecisionTree`): per layer, whether it has a catch-all
//! entry (no positive tag), and how many picks survive all layers, testing
//! entries against the item's tags with ancestors and without. Asserts:
//! only the rarity layers lack a catch-all (so only they drop items), no v2
//! config carries layers or themes, ancestors change nothing, (LIVE 5.0)
//! nearly every v3 config gets its layers and filters from themes, and no
//! slot without a loot config spawns an entity that reaches a loot table (it
//! would take other themes than the slot's).
//!
//! ```bash
//! cargo run -p sc-loot --release --example secondary_dig
//! ```

use std::collections::{BTreeMap, HashSet};

use sc_extract::{
    AssetConfig, AssetData, AssetSource, Datacore, Guid, RecordCollection, ReferenceGraph,
};
use sc_items::Items;
use sc_loot::{Generation, LootTables, Lootables, Selector};
use sc_tags::Tags;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let install = sc_discovery::discover_primary()?;
    let assets = AssetSource::from_install(&install)?;
    let data = AssetData::extract(&assets, &AssetConfig::standard())?;
    let datacore = Datacore::parse(&assets, &data)?;
    let items = Items::build(datacore.records());
    let tags = Tags::build(datacore.records());
    let tables = LootTables::build(&datacore, &items, &tags);
    let lootables = Lootables::build(&datacore, &tables);
    let store = datacore.records();
    let own = |g: &Guid| -> HashSet<Guid> {
        store
            .records
            .multi_feature
            .entity_class_definition
            .get(g)
            .and_then(|h| h.get(&store.pools))
            .map(|e| e.tags.iter().copied().collect())
            .unwrap_or_default()
    };
    let mut layers: BTreeMap<String, (bool, usize)> = BTreeMap::new();
    let (mut configs, mut before, mut after_closure, mut after_own) = (0, 0usize, 0usize, 0usize);
    let mut v2_with_layers = 0;
    let (mut v3, mut themed) = (0, 0);
    for (_, l) in lootables.iter() {
        for c in &l.configs {
            match c.table_used(&tables).and_then(|t| tables.get(&t)) {
                Some(t) if t.generation == Generation::V2 => assert!(c.themes.is_empty()),
                Some(_) => {
                    v3 += 1;
                    themed += usize::from(!c.themes.is_empty());
                    assert!(
                        c.themes.is_empty() || c.pool_filter.is_some() || !c.secondary.is_empty()
                    );
                }
                None => {}
            }
            if c.secondary.is_empty() {
                continue;
            }
            for g in &c.secondary {
                let catch_all = g
                    .entries
                    .iter()
                    .any(|e| matches!(&e.selector, Selector::Tags(t) if t.positive.is_empty()));
                layers
                    .entry(g.name.clone())
                    .or_insert((catch_all, g.entries.len()));
            }
            let Some(t) = c.tables().find_map(|t| tables.get(&t)) else {
                continue;
            };
            if t.generation == Generation::V2 {
                v2_with_layers += 1;
                continue;
            }
            configs += 1;
            let picks: HashSet<&Guid> = t
                .archetypes
                .iter()
                .flat_map(|a| a.archetype.entries.iter().flat_map(|e| &e.items))
                .collect();
            before += picks.len();
            let survives = |i: &Guid, closure: bool| {
                let mine = own(i);
                c.secondary.iter().all(|g| {
                    g.entries.iter().any(|e| match &e.selector {
                        Selector::Tags(term) if closure => tables.selects(term, i),
                        Selector::Tags(term) => {
                            term.positive.iter().all(|p| mine.contains(p))
                                && !term.negative.iter().any(|n| mine.contains(n))
                        }
                        _ => true,
                    })
                })
            };
            after_closure += picks.iter().filter(|i| survives(i, true)).count();
            after_own += picks.iter().filter(|i| survives(i, false)).count();
        }
    }
    println!("{themed} of {v3} v3 configs name themes");
    assert!(themed * 10 > v3 * 9);
    println!("layers (catch-all, entries):");
    for (n, (c, e)) in &layers {
        println!("  {n:<45} catch-all {c:<5} {e} entries");
    }
    println!(
        "{configs} v3 configs with layers ({v2_with_layers} v2 ones): picks {before}, \
         surviving with ancestor tags {after_closure}, with own tags {after_own}"
    );
    // Only the rarity layers lack a catch-all, so only they filter; their
    // entries use leaf tags, so ancestors make no difference.
    let filtering: Vec<&String> = layers
        .iter()
        .filter(|(_, (c, _))| !c)
        .map(|(n, _)| n)
        .collect();
    assert!(!filtering.is_empty());
    assert!(filtering.iter().all(|n| n.starts_with("Theme_Rarity_")));
    assert_eq!(v2_with_layers, 0, "a v2 config carries layers: unused");
    assert!(after_closure < before);
    assert_eq!(after_closure, after_own);
    // What the slots without a loot config spawn, by any reference.
    let pools = &store.pools;
    let graph = ReferenceGraph::from_database(datacore.db());
    let bears = |g: &Guid| lootables.contains(g) || tables.contains(g);
    let mut plain: HashSet<Guid> = HashSet::new();
    for slot in pools.multi_feature.sub_harvestable_slot.iter().flatten() {
        let class = slot.harvestable_entity_class.or_else(|| {
            let presets = &store.records.multi_feature.harvestable_preset;
            presets.get(&slot.harvestable?)?.get(pools)?.entity_class
        });
        plain.extend(class.filter(|_| slot.loot_config.is_none()));
    }
    let own = |g: &&Guid| bears(g) || graph.outgoing(g).iter().any(bears);
    let looting = plain.iter().filter(own).count();
    let classes = &store.records.multi_feature.entity_class_definition;
    let control = classes.keys().filter(own).count();
    println!(
        "{} classes spawned without a loot config, {looting} with loot of their own \
         ({control} of all classes have some)",
        plain.len()
    );
    assert!(plain.len() > 100 && control > 100 && looting == 0);
    Ok(())
}
