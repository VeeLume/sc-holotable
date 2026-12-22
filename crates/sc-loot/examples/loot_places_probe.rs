//! How far below the planet the object containers can place loot, and what
//! the containers that hold it are.
//!
//! For every realization of a socpak that places loot: the star-map place
//! [`ObjectContainers::places_of`] finds, and, when that is a planet or a
//! moon, whether a placement on the way carries a mission template or a
//! position, and how far the nearest named place on the same body is.
//!
//! ```bash
//! cargo run -p sc-loot --release --example loot_places_probe
//! ```

use std::collections::{BTreeMap, HashMap};

use sc_extract::object_container::XmlNode;
use sc_extract::{AssetConfig, AssetData, AssetSource, Datacore, Guid, RecordCollection};
use sc_items::Items;
use sc_locations::{LocationKind, Locations, ObjectContainers, PlacementId, normalize_socpak_path};
use sc_loot::{LootPlacements, LootTables, LootableKind, Lootables, Placed};
use sc_tags::Tags;

/// One way up from a socpak to a star-map place.
struct Way {
    place: Guid,
    /// Placements below the place, innermost first.
    chain: Vec<PlacementId>,
    /// Summed `Pos` below the place; `None` when a step has none.
    offset: Option<[f64; 3]>,
}

fn ways(oc: &ObjectContainers, socpak: &str) -> Vec<Way> {
    let mut out = Vec::new();
    let mut stack: Vec<(PlacementId, Vec<PlacementId>, Option<[f64; 3]>)> = oc
        .nesting(socpak)
        .iter()
        .map(|&i| (i, vec![], Some([0.0; 3])))
        .collect();
    while let Some((id, mut chain, offset)) = stack.pop() {
        if chain.len() >= 64 || out.len() >= 20_000 {
            continue;
        }
        let p = oc.get(id);
        if let Some(place) = p.starmap_guid() {
            out.push(Way {
                place,
                chain,
                offset,
            });
            continue;
        }
        let offset = offset
            .zip(p.position())
            .map(|(a, b)| [a[0] + b[0], a[1] + b[1], a[2] + b[2]]);
        chain.push(id);
        match oc.parent_entity(id) {
            Some(up) => stack.push((up, chain, offset)),
            None => stack.extend(
                oc.nesting(p.socpak())
                    .iter()
                    .map(|&up| (up, chain.clone(), offset)),
            ),
        }
    }
    out
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let install = sc_discovery::discover_primary()?;
    println!("{} v{}", install.channel, install.short_version());
    let assets = AssetSource::from_install(&install)?;
    let data = AssetData::extract(&assets, &AssetConfig::standard())?;
    let datacore = Datacore::parse(&assets, &data)?;
    let locale = &data.locale;
    let items = Items::build(datacore.records());
    let tags = Tags::build(datacore.records());
    let tables = LootTables::build(&datacore, &items, &tags);
    let lootables = Lootables::build(&datacore, &tables);
    let placements = LootPlacements::cook(&assets, &lootables)?;
    let roots: Vec<String> = assets
        .find(|n| n.to_ascii_lowercase().ends_with(".socpak"))
        .map(|e| normalize_socpak_path(e.name))
        .collect();
    let (oc, _) = ObjectContainers::walk(&assets, &roots, |_, _, _: &XmlNode| Vec::<()>::new())?;
    let star_map = Locations::build(datacore.records());
    let record = |g: &Guid| {
        datacore
            .db()
            .record(g)
            .and_then(|r| {
                r.name()
                    .map(|n| n.rsplit('.').next().unwrap_or(n).to_string())
            })
            .unwrap_or_else(|| g.to_string())
    };

    // Named places below each body, with their offset from it.
    let mut named: HashMap<Guid, Vec<(Guid, [f64; 3])>> = HashMap::new();
    for (id, p) in oc.iter() {
        let Some(place) = p.starmap_guid() else {
            continue;
        };
        if let Some((anchor, at)) = oc.anchor_frame(id)
            && let Some(body) = oc.get(anchor).starmap_guid()
        {
            named.entry(body).or_default().push((place, at));
        }
    }

    let mut per_socpak: BTreeMap<&str, usize> = BTreeMap::new();
    for p in placements.values().flatten() {
        *per_socpak.entry(&p.socpak).or_default() += p.count;
    }
    // Kind of the place found -> (realizations, loot entities).
    let mut kinds: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let (mut unplaced, mut body, mut leaf, mut positioned) = (0usize, 0usize, 0usize, 0usize);
    let mut near = [0usize; 5];
    let mut samples: BTreeMap<String, usize> = BTreeMap::new();
    for (socpak, count) in &per_socpak {
        let ways = ways(&oc, socpak);
        if ways.is_empty() {
            unplaced += count;
            continue;
        }
        for w in ways {
            let kind = star_map.kind(&w.place);
            let k = kinds
                .entry(kind.map_or("?".into(), |k| k.as_dcb_str().to_string()))
                .or_default();
            k.0 += 1;
            k.1 += count;
            if !matches!(kind, Some(LocationKind::Planet | LocationKind::Moon)) {
                continue;
            }
            body += count;
            if w.chain.iter().any(|&i| oc.get(i).is_mission_leaf()) {
                leaf += count;
            }
            let outer = w.chain.last().map(|&i| oc.get(i));
            *samples
                .entry(format!(
                    "{} | {} | {}",
                    record(&w.place),
                    outer.map_or("-", |p| p.entity_name()),
                    outer.map_or("-", |p| p.socpak())
                ))
                .or_default() += count;
            let Some(at) = w.offset else { continue };
            positioned += count;
            let d = named
                .get(&w.place)
                .into_iter()
                .flatten()
                .map(|(_, p)| {
                    ((p[0] - at[0]).powi(2) + (p[1] - at[1]).powi(2) + (p[2] - at[2]).powi(2))
                        .sqrt()
                })
                .fold(f64::INFINITY, f64::min);
            let bin = [500.0, 2_000.0, 10_000.0, 50_000.0]
                .iter()
                .position(|m| d <= *m)
                .unwrap_or(4);
            near[bin] += count;
        }
    }
    println!("place found -> socpak realizations / loot entities");
    for (k, (r, e)) in &kinds {
        println!("  {k:<28} {r:>6} {e:>7}");
    }
    println!("  (nothing includes the socpak)       {unplaced:>7}");
    println!(
        "on a planet or moon: {body}; with a mission template on the way {leaf}; positioned {positioned}"
    );
    println!("  nearest named place within 0.5 / 2 / 10 / 50 km / farther: {near:?}");
    let mut top: Vec<_> = samples.iter().collect();
    top.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    println!(
        "{} distinct outermost containers on bodies; the biggest:",
        top.len()
    );
    for (s, n) in top.iter().take(30) {
        println!("  {n:>5} {s}");
    }

    // What holds the loot.
    let mut holders: HashMap<Option<Guid>, usize> = HashMap::new();
    for (g, l) in lootables.iter() {
        let hosts: Vec<Option<Guid>> = placements.get(g).map_or(vec![], |v| {
            v.iter()
                .map(|p| match p.placed {
                    Placed::Entity => Some(*g),
                    Placed::Container { entity } => entity,
                })
                .collect()
        });
        let own = (l.kind == LootableKind::Entity).then_some(*g);
        for c in &l.configs {
            match c.container.or(own) {
                Some(h) => *holders.entry(Some(h)).or_default() += 1,
                None if hosts.is_empty() => *holders.entry(None).or_default() += 1,
                None => hosts
                    .iter()
                    .for_each(|h| *holders.entry(*h).or_default() += 1),
            }
        }
    }
    let text = |h: &Option<Guid>| {
        h.and_then(|g| items.get(&g)?.display_name(locale))
            .filter(|n| !n.contains("PLACEHOLDER"))
    };
    let mut types: BTreeMap<String, (usize, usize, usize)> = BTreeMap::new();
    for (h, n) in &holders {
        let t = match h {
            None => "unknown holder".to_string(),
            Some(g) => items.get(g).map_or("no AttachDef".into(), |i| {
                format!(
                    "{} / {}",
                    i.item_type.as_dcb_str(),
                    i.item_sub_type.as_dcb_str()
                )
            }),
        };
        let e = types.entry(t).or_default();
        e.0 += 1;
        e.1 += n;
        e.2 += usize::from(text(h).is_some());
    }
    println!("holder type: entities / configs / entities with a display name");
    for (t, (e, c, n)) in &types {
        println!("  {e:>4} {c:>5} {n:>4}  {t}");
    }
    let mut list: Vec<_> = holders.iter().collect();
    list.sort_by(|a, b| {
        b.1.cmp(a.1)
            .then(a.0.map(|g| g.to_string()).cmp(&b.0.map(|g| g.to_string())))
    });
    println!("the most used holders:");
    for (h, n) in list.iter().take(45) {
        println!(
            "  {n:>5} {:<60} {}",
            h.map_or("-".into(), |g| record(&g)),
            text(h).unwrap_or("-")
        );
    }
    let entity: Vec<&Guid> = lootables
        .iter()
        .filter(|(_, l)| l.kind == LootableKind::Entity)
        .map(|(g, _)| g)
        .collect();
    println!(
        "{} lootable entities (NPCs, corpses, carryables), {} placed somewhere; {} harvestable configs",
        entity.len(),
        entity.iter().filter(|g| placements.contains(g)).count(),
        lootables.len() - entity.len()
    );
    Ok(())
}
