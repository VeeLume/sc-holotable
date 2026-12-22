//! What the data says about who and what holds loot: the entity tags of the
//! loot containers, and whether a mission's NPC slot can be joined to the
//! NPC entities that carry a loot table, by the slot's character tags.
//!
//! ```bash
//! cargo run -p sc-acquisitions --release --example loot_holders_probe
//! ```

use std::collections::{BTreeMap, HashMap, HashSet};

use sc_acquisitions::RecordCollection;
use sc_extract::generated::EItemType;
use sc_extract::{AssetConfig, AssetData, AssetSource, Datacore, Guid};
use sc_items::Items;
use sc_loot::{LootTables, LootableKind, Lootables};
use sc_missions::{Encounter, Missions};
use sc_tags::Tags;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let install = sc_discovery::discover_primary()?;
    println!("{} v{}", install.channel, install.short_version());
    let assets = AssetSource::from_install(&install)?;
    let data = AssetData::extract(&assets, &AssetConfig::standard())?;
    let datacore = Datacore::parse(&assets, &data)?;
    let items = Items::build(datacore.records());
    let tags = Tags::build(datacore.records());
    let tables = LootTables::build(&datacore, &items, &tags);
    let lootables = Lootables::build(&datacore, &tables);
    let missions = Missions::build(&datacore);
    let store = datacore.records();
    let entity_tags = |g: &Guid| -> Vec<Guid> {
        store
            .records
            .multi_feature
            .entity_class_definition
            .get(g)
            .and_then(|h| h.get(&store.pools))
            .map_or(vec![], |e| e.tags.clone())
    };

    // Tags on the containers loot slots spawn.
    let holders: HashSet<Guid> = lootables
        .values()
        .flat_map(|l| &l.configs)
        .filter_map(|c| c.container)
        .collect();
    let mut by_tag: BTreeMap<String, usize> = BTreeMap::new();
    let mut untagged = 0;
    for h in &holders {
        let t = entity_tags(h);
        untagged += usize::from(t.is_empty());
        for t in t {
            *by_tag.entry(tags.path(&t).join(" > ")).or_default() += 1;
        }
    }
    println!(
        "{} slot containers, {untagged} without entity tags",
        holders.len()
    );
    for (t, n) in &by_tag {
        println!("  {n:>4} {t}");
    }

    // Lootable NPCs and corpses, with their tags and every ancestor.
    let actors: HashMap<Guid, HashSet<Guid>> = lootables
        .iter()
        .filter(|(g, l)| {
            l.kind == LootableKind::Entity
                && items
                    .get(g)
                    .is_some_and(|i| i.item_type == EItemType::NOITEM_Player)
        })
        .map(|(g, _)| {
            let mut all: HashSet<Guid> = HashSet::new();
            for t in entity_tags(g) {
                all.extend(tags.ancestors(&t).map(|a| a.guid));
                all.insert(t);
            }
            (*g, all)
        })
        .collect();
    let tagged = actors.values().filter(|t| !t.is_empty()).count();
    println!(
        "{} lootable actors, {tagged} with entity tags",
        actors.len()
    );
    let carried: HashSet<Guid> = actors.values().flatten().copied().collect();

    let (mut slots, mut with_tags, mut all_known, mut matched) = (0, 0, 0, 0);
    let mut widths: Vec<usize> = Vec::new();
    let mut missions_hit: HashSet<Guid> = HashSet::new();
    let mut actors_hit: HashSet<Guid> = HashSet::new();
    let mut unknown: BTreeMap<String, usize> = BTreeMap::new();
    let mut memo: HashMap<Vec<Guid>, Vec<Guid>> = HashMap::new();
    for m in &missions.contracts {
        for e in &m.encounters {
            let Encounter::Npcs(n) = e else { continue };
            for s in n.phases.iter().flat_map(|p| p.all_options()) {
                slots += 1;
                let want = &s.character_tags.guids;
                if want.is_empty() {
                    continue;
                }
                with_tags += 1;
                let missing: Vec<&Guid> = want.iter().filter(|t| !carried.contains(t)).collect();
                for t in &missing {
                    *unknown.entry(tags.path(t).join(" > ")).or_default() += 1;
                }
                all_known += usize::from(missing.is_empty());
                let hits = memo.entry(want.clone()).or_insert_with(|| {
                    actors
                        .iter()
                        .filter(|(_, have)| want.iter().all(|t| have.contains(t)))
                        .map(|(g, _)| *g)
                        .collect()
                });
                if !hits.is_empty() {
                    matched += 1;
                    widths.push(hits.len());
                    missions_hit.insert(m.id);
                    actors_hit.extend(hits.iter());
                }
            }
        }
    }
    widths.sort_unstable();
    println!(
        "{slots} NPC slots, {with_tags} with character tags, {all_known} with only tags lootable actors carry"
    );
    println!(
        "strict all-tags match: {matched} slots in {} missions, {} of the actors; median width {}, widest {}",
        missions_hit.len(),
        actors_hit.len(),
        widths.get(widths.len() / 2).unwrap_or(&0),
        widths.last().unwrap_or(&0)
    );
    let mut u: Vec<_> = unknown.into_iter().collect();
    u.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    println!("character tags no lootable actor carries:");
    for (t, n) in u.iter().take(15) {
        println!("  {n:>5} {t}");
    }
    Ok(())
}
