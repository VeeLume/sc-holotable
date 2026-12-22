//! Which map files name a `HierarchicalContextualDataPresetRecord` (faction,
//! tint, wear and loot themes of a place), a `LootThemeRecord` or a slot
//! preset (`SubHarvestableMultiConfigRecord`), and in which element. An
//! argument limits it to socpaks whose path contains it.
//!
//! ```bash
//! cargo run -p sc-loot --release --example context_theme_dig -- nyx1.socpak
//! ```

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use sc_extract::object_container::{Socpak, XmlNode, decode};
use sc_extract::{AssetConfig, AssetData, AssetSource, Datacore};

#[derive(Default)]
struct Found {
    /// Element path and attribute -> count, one example.
    elements: BTreeMap<String, (usize, String)>,
    /// Record -> socpak -> count.
    records: BTreeMap<String, BTreeMap<String, usize>>,
    /// Elements whose tag or `__type` is about contextual data.
    contextual: BTreeMap<String, (usize, String)>,
    unreadable: usize,
}

fn visit(
    n: &XmlNode,
    path: &str,
    pak: &str,
    ext: &str,
    names: &BTreeMap<String, String>,
    f: &mut Found,
) {
    // Depth is that of the file, a few dozen at most.
    let path = format!("{path}/{}", n.tag);
    let short: String = path.rsplit('/').take(4).collect::<Vec<_>>().join(" < ");
    for (k, v) in &n.attrs {
        if let Some(p) = names.get(&v.to_ascii_lowercase()) {
            let e = f.elements.entry(format!("{k} @ {short} [{ext}]"));
            e.or_insert((0, format!("{pak}: {:?}", n.attrs))).0 += 1;
            *f.records
                .entry(p.clone())
                .or_default()
                .entry(pak.to_string())
                .or_default() += 1;
        }
    }
    let ty = n.attr("__type").unwrap_or("");
    if [n.tag.as_str(), ty]
        .iter()
        .any(|t| t.contains("Contextual") || t.contains("ContextData") || t.contains("HCD"))
    {
        let e = f.contextual.entry(format!("{ty} @ {short}"));
        e.or_insert((0, format!("{pak}: {:?}", n.attrs))).0 += 1;
    }
    for c in &n.children {
        visit(c, &path, pak, ext, names, f);
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let install = sc_discovery::discover_primary()?;
    let assets = AssetSource::from_install(&install)?;
    let data = AssetData::extract(&assets, &AssetConfig::standard())?;
    let datacore = Datacore::parse(&assets, &data)?;
    let names: BTreeMap<String, String> = datacore
        .db()
        .all_records()
        .filter(|r| {
            matches!(
                r.type_name(),
                Some(
                    "HierarchicalContextualDataPresetRecord"
                        | "LootThemeRecord"
                        | "SubHarvestableMultiConfigRecord"
                )
            )
        })
        .map(|r| (r.id().to_string(), r.name().unwrap_or("?").to_string()))
        .collect();
    println!("{} presets and themes", names.len());
    let only = std::env::args().nth(1).unwrap_or_default();
    let paks: Vec<_> = assets
        .find(|n| {
            let n = n.to_ascii_lowercase();
            n.ends_with(".socpak") && n.contains(&only)
        })
        .collect();
    let next = AtomicUsize::new(0);
    let all = Mutex::new(Found::default());
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                while let Some(e) = paks.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let pak = assets.read_entry(e).and_then(Socpak::open);
                    let Ok(mut pak) = pak else {
                        all.lock().unwrap().unreadable += 1;
                        continue;
                    };
                    for i in 0..pak.len() {
                        let Ok(raw) = pak.read(i) else { continue };
                        let member = pak.name(i).unwrap_or_default();
                        // `nyx1/hcd/<guid>.xml` -> `hcd`.
                        let folder = member.split(['/', '\\']).nth(1).unwrap_or("");
                        if let Ok(Some(root)) = decode(&raw) {
                            visit(&root, "", e.name, folder, &names, &mut all.lock().unwrap());
                        }
                    }
                }
            });
        }
    });
    let f = all.into_inner().unwrap();
    println!("{} socpaks, {} unreadable", paks.len(), f.unreadable);
    println!("references: {:#?}", f.elements);
    println!("contextual elements: {:#?}", f.contextual);
    for (p, socpaks) in &f.records {
        println!("{p}: {} socpaks", socpaks.len());
        for (s, n) in socpaks.iter().take(15) {
            println!("    {n} x {s}");
        }
    }
    Ok(())
}
