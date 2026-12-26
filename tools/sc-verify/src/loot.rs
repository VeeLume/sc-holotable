//! `sc-loot`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use sc_extract::{Guid, RecordCollection};
use sc_locations::{InteriorRoot, LocationInterior, LocationKind, ObjectContainers};
use sc_loot::{
    ContainerKind, Generation, Holder, HolderKind, HolderSize, Holders, LootableKind, MAX_RESULTS,
    NEAR_RANGE, Placed, PoolFilter, Selector, SpotAt,
};

use crate::world::World;
use crate::{Check, Outcome};

pub const CHECKS: &[Check] = &[
    ("loot::tables", tables),
    ("loot::antiques", antiques),
    ("loot::lootables", lootables),
    ("loot::secondary_layers", secondary_layers),
    ("loot::generic_filter", generic_filter),
    ("loot::v3_themes", v3_themes),
    ("loot::spawned_entities_bring_no_loot", spawned_entities),
    ("loot::geometry_tags", geometry_tags),
    ("loot::shares", shares),
    ("loot::simulated_fills", simulated_fills),
    ("loot::placements", placements),
    ("loot::slots", slots),
    ("loot::spots", spots),
    ("loot::distribution_centres", distribution_centres),
    ("loot::nyx_outposts", nyx_outposts),
    ("loot::near_places", near_places),
    ("loot::holders", holders),
    ("loot::drops", drops),
];

/// Both generations are read (LIVE 5.0's counts).
fn tables(w: &World) -> Outcome {
    let of = |g| w.tables().values().filter(|t| t.generation == g).count();
    let counts = (of(Generation::V2), of(Generation::V3));
    assert_eq!(counts, (161, 64), "v2 and v3 tables of 5.0");
    Ok(format!("{} v2, {} v3", counts.0, counts.1))
}

/// The Antiques archetype picks what is tagged below it (medals, Hadesian
/// fragments, currency bars, scrip), and not the 12 chess pieces that carry
/// its tag but not `LootGeneration.CanGenerateAsLoot`.
fn antiques(w: &World) -> Outcome {
    let picked: HashSet<Guid> = (w.tables().values())
        .flat_map(|t| &t.archetypes)
        .filter(|a| (a.archetype.record).is_some_and(|r| w.name(&r) == "V3LootArchetype_Antiques"))
        .flat_map(|a| a.archetype.entries.iter().flat_map(|e| &e.items))
        .copied()
        .collect();
    assert_eq!(picked.len(), 20);
    let odd = picked.iter().map(|g| w.name(g));
    let odd: Vec<String> = odd.filter(|n| !n.starts_with("Carryable_1H_")).collect();
    assert!(odd.is_empty(), "{odd:?}");
    Ok("20 items, no chess pieces".into())
}

/// Lootables by kind, and every table they name exists but a test corpse's.
fn lootables(w: &World) -> Outcome {
    let mut kinds: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut dangling = Vec::new();
    for (guid, l) in w.lootables().iter() {
        let k = kinds.entry(format!("{:?}", l.kind)).or_default();
        k.0 += 1;
        k.1 += l.configs.len();
        let tables = l.configs.iter().flat_map(|c| c.tables());
        dangling.extend(
            tables
                .filter(|t| !w.tables().contains(t))
                .map(|_| w.name(guid)),
        );
    }
    let of = |k| kinds.get(&format!("{k:?}")).copied();
    assert_eq!(of(LootableKind::Entity), Some((458, 458)));
    assert_eq!(of(LootableKind::Harvestable), Some((140, 2211)));
    assert_eq!(dangling, ["Corpse_Male_Gravity_Lootable_TEST"]);
    Ok(format!("{kinds:?}"))
}

/// Secondary groups weight the picks and add none: v2 ones are rarity bands,
/// v3 ones manufacturer weights and the themes' rarity and flavour.
fn secondary_layers(w: &World) -> Outcome {
    let tags = w.tags();
    let rarity = *tags
        .by_name("LootRarity")
        .first()
        .ok_or("no LootRarity tag")?;
    let mut bands = 0;
    for t in w.tables().values() {
        for g in t.archetypes.iter().flat_map(|a| &a.archetype.secondary) {
            for e in &g.entries {
                let Selector::Tags(term) = &e.selector else {
                    panic!("v2 secondary {} has no tag selector", g.name);
                };
                let mut positive = term.positive.iter();
                assert!(
                    positive.all(|p| tags.is_descendant_of(p, &rarity)),
                    "v2 secondary {} is not a rarity band",
                    g.name
                );
                bands += 1;
            }
        }
    }
    let layers: BTreeSet<&str> = (w.lootables().values())
        .flat_map(|l| &l.configs)
        .flat_map(|c| &c.secondary)
        .map(|g| g.name.as_str())
        .collect();
    for n in &layers {
        let known = n.starts_with("V3ManufacturerWeights_")
            || n.starts_with("Theme_Rarity_")
            || ["Flavour", "Specified faction"].contains(n);
        assert!(known, "an unknown v3 layer: {n}");
    }
    Ok(format!("{bands} v2 bands, {} v3 layers", layers.len()))
}

/// `V3PoolFilter_Generic` (no faction, no special-event items) narrows what
/// the tables can drop, by itself and after the filters of any themes.
fn generic_filter(w: &World) -> Outcome {
    let configs = || w.lootables().values().flat_map(|l| &l.configs);
    let droppable: HashSet<&Guid> = configs()
        .flat_map(|c| c.tables())
        .filter_map(|t| w.tables().get(&t))
        .flat_map(|t| t.items())
        .collect();
    // One config per set of themes: those decide the filters before it.
    let mut filters: HashMap<&[Guid], &PoolFilter> = HashMap::new();
    for c in configs() {
        let generic = |r: Guid| w.name(&r) == "V3PoolFilter_Generic";
        if let Some(f) = &c.pool_filter
            && c.pool_filter_record.is_some_and(generic)
        {
            filters.insert(&c.themes, f);
        }
    }
    assert!(!filters.is_empty(), "no lootable uses V3PoolFilter_Generic");
    let mut kept: Vec<usize> = Vec::new();
    for filter in filters.values() {
        assert!(matches!(filter, PoolFilter::Sequence(_)));
        let admitted = droppable.iter().filter(|g| w.tables().admits(filter, g));
        kept.push(admitted.count());
    }
    kept.sort_unstable();
    let (least, most) = (kept[0], kept[kept.len() - 1]);
    assert!(0 < least && most < droppable.len(), "{least} to {most}");
    Ok(format!(
        "keeps {least} to {most} of {} items, by themes",
        droppable.len()
    ))
}

/// What the layers do if one keeps only the items an entry of it matches
/// (client `MakeArchetypeDecisionTree`). Nearly every v3 config gets its layers and filters from themes and no v2
/// one has any; only the rarity layers lack a catch-all entry, so only they
/// drop items; and entries tested against an item's own tags or its
/// ancestors' agree.
fn v3_themes(w: &World) -> Outcome {
    let store = w.datacore.records();
    let classes = &store.records.multi_feature.entity_class_definition;
    let own = |g: &Guid| -> HashSet<Guid> {
        (classes.get(g).and_then(|h| h.get(&store.pools)))
            .map(|e| e.tags.iter().copied().collect())
            .unwrap_or_default()
    };
    let mut filtering: BTreeSet<&str> = BTreeSet::new();
    let (mut v3, mut themed) = (0, 0);
    let (mut before, mut with_ancestors, mut with_own) = (0, 0, 0);
    for c in w.lootables().values().flat_map(|l| &l.configs) {
        match c
            .table_used(w.tables())
            .and_then(|t| w.tables().get(&t))
            .map(|t| t.generation)
        {
            Some(Generation::V2) => assert!(c.themes.is_empty(), "a v2 config names themes"),
            Some(_) => {
                v3 += 1;
                themed += usize::from(!c.themes.is_empty());
                let effect = c.pool_filter.is_some() || !c.secondary.is_empty();
                assert!(c.themes.is_empty() || effect, "themes without an effect");
            }
            None => {}
        }
        if c.secondary.is_empty() {
            continue;
        }
        for g in &c.secondary {
            let any = |s: &Selector| matches!(s, Selector::Tags(t) if t.positive.is_empty());
            if !g.entries.iter().any(|e| any(&e.selector)) {
                filtering.insert(&g.name);
            }
        }
        let Some(t) = c.tables().find_map(|t| w.tables().get(&t)) else {
            continue;
        };
        assert!(t.generation != Generation::V2, "a v2 config carries layers");
        let entries = t.archetypes.iter().flat_map(|a| &a.archetype.entries);
        let picks: HashSet<&Guid> = entries.flat_map(|e| &e.items).collect();
        before += picks.len();
        for item in picks {
            let mine = own(item);
            let survives = |ancestors: bool| {
                (c.secondary.iter()).all(|g| {
                    g.entries.iter().any(|e| match &e.selector {
                        Selector::Tags(term) if ancestors => w.tables().selects(term, item),
                        Selector::Tags(term) => {
                            term.positive.iter().all(|p| mine.contains(p))
                                && !term.negative.iter().any(|n| mine.contains(n))
                        }
                        _ => true,
                    })
                })
            };
            with_ancestors += usize::from(survives(true));
            with_own += usize::from(survives(false));
        }
    }
    assert!(themed * 10 > v3 * 9, "{themed} of {v3} v3 configs themed");
    assert!(!filtering.is_empty());
    assert!(
        filtering.iter().all(|n| n.starts_with("Theme_Rarity_")),
        "{filtering:?}"
    );
    assert!(with_ancestors < before);
    assert_eq!(with_ancestors, with_own);
    Ok(format!("{themed} of {v3} v3 configs name themes"))
}

/// No slot without a loot config spawns an entity that reaches a loot table:
/// that one would take the place's themes only, not the slot preset's.
fn spawned_entities(w: &World) -> Outcome {
    let store = w.datacore.records();
    let pools = &store.pools;
    let bears = |g: &Guid| w.lootables().contains(g) || w.tables().contains(g);
    let own = |g: &Guid| bears(g) || w.graph().outgoing(g).iter().any(bears);
    let mut spawned: HashSet<Guid> = HashSet::new();
    for slot in pools.multi_feature.sub_harvestable_slot.iter().flatten() {
        let class = slot.harvestable_entity_class.or_else(|| {
            let presets = &store.records.multi_feature.harvestable_preset;
            presets.get(&slot.harvestable?)?.get(pools)?.entity_class
        });
        spawned.extend(class.filter(|_| slot.loot_config.is_none()));
    }
    let looting = spawned.iter().filter(|g| own(g)).map(|g| w.name(g));
    let looting: Vec<String> = looting.collect();
    assert!(looting.is_empty(), "{looting:?}");
    // The same test does find those that have loot.
    let classes = &store.records.multi_feature.entity_class_definition;
    let control = classes.keys().filter(|g| own(g)).count();
    assert!(spawned.len() > 100 && control > 100);
    Ok(format!(
        "{} classes, none of the {control} with loot",
        spawned.len()
    ))
}

/// A slot's geometry tag picks a look of its container that the bare record
/// does not have, a slot has one at most, and the plain loot boxes are never
/// left without.
fn geometry_tags(w: &World) -> Outcome {
    let pools = &w.datacore.records().pools;
    for slot in pools.multi_feature.sub_harvestable_slot.iter().flatten() {
        let geometries = || slot.geometries.iter().filter_map(|g| g.get(pools));
        assert!(geometries().all(|g| g.tag.is_some()), "a geometry untagged");
        assert!(geometries().count() <= 1, "a slot with several geometries");
    }
    let mut painted: BTreeMap<String, BTreeMap<&str, usize>> = BTreeMap::new();
    let mut bare: BTreeMap<String, usize> = BTreeMap::new();
    let mut same: BTreeSet<String> = BTreeSet::new();
    for c in w.lootables().values().flat_map(|l| &l.configs) {
        let Some(container) = c.container else {
            assert!(c.geometry_tags.is_empty(), "tags without a container");
            continue;
        };
        let name = w.name(&container);
        if c.geometry_tags.is_empty() {
            *bare.entry(name).or_default() += 1;
            continue;
        }
        let visual = (w.visuals().get(&container)).ok_or(format!("no visual of {name}"))?;
        for tag in &c.geometry_tags {
            let tag = &w.tags().get(tag).ok_or("an unknown geometry tag")?.name;
            if visual.look(&[tag]) == visual.look(&[]) {
                same.insert(format!("{name} {tag}"));
            }
            let n = painted.entry(name.clone()).or_default();
            *n.entry(tag).or_default() += 1;
        }
    }
    assert!(same.is_empty(), "no look of their own: {same:?}");
    for size in ["Small", "Medium", "Large"] {
        let name = format!("Lootable_Container_{size}");
        assert!(painted.contains_key(&name) && !bare.contains_key(&name));
    }
    Ok(format!("{painted:?}, {} containers without", bare.len()))
}

/// Every droppable item has a volume, and a config's shares add up to its
/// chance to generate.
fn shares(w: &World) -> Outcome {
    let mut droppable: HashSet<Guid> = HashSet::new();
    let mut configs = 0;
    for c in w.lootables().values().flat_map(|l| &l.configs) {
        droppable.extend(w.tables().drops(c));
        let sum: f64 = w.tables().shares(c).iter().map(|(_, p)| p).sum();
        let chance = f64::from(c.chance_to_generate.clamp(0.0, 1.0));
        assert!(sum == 0.0 || (sum - chance).abs() < 1e-6, "{sum} {chance}");
        configs += 1;
    }
    let sized = |g: &&Guid| w.items().get(g).is_some_and(|i| i.occupancy.is_some());
    let bare: Vec<String> = (droppable.iter().filter(|g| !sized(g)))
        .map(|g| w.name(g))
        .collect();
    assert!(bare.is_empty(), "without a volume: {bare:?}");
    Ok(format!("{} items, {configs} configs", droppable.len()))
}

/// An outlaw outpost's slots: a known capacity bounds a fill, and no item's
/// chance exceeds its expected count.
fn simulated_fills(w: &World) -> Outcome {
    const WHO: &str = "LootGeneration_SlotPreset_ColonialOutpost_Outlaw_Small";
    let (_, lootable) = (w.lootables().iter())
        .find(|(g, _)| w.name(g) == WHO)
        .ok_or("no such lootable")?;
    let mut bounded = 0;
    for c in lootable.configs.iter().take(4) {
        let capacity = (c.container)
            .and_then(|g| w.items().get(&g))
            .and_then(|i| i.inventory.as_ref())
            .and_then(|inv| inv.scu());
        let volume = |g: &Guid| w.items().get(g).and_then(|i| i.occupancy);
        let odds = w.tables().simulate(c, capacity, volume, 20_000, 42);
        if capacity.is_some() {
            assert!(odds.results < f64::from(MAX_RESULTS), "an unbounded fill");
            bounded += 1;
        }
        for d in &odds.drops {
            assert!(d.expected + 1e-9 >= d.chance && d.chance <= 1.0);
        }
    }
    assert!(bounded > 0, "no config has a known capacity");
    Ok(format!("{bounded} bounded configs"))
}

/// The maps place lootables, most spawn points at a place of the star map,
/// and the distribution centres' areas find theirs (5.0's rooms list them in
/// a cooked member).
fn placements(w: &World) -> Outcome {
    let placements = w.loot_placements();
    assert!(placements.len() >= 100);
    let cave = w.entity("Corpse_Male_Cave")?;
    assert!(placements.contains(&cave), "cave corpses are placed");
    let (mut points, mut reached, mut centres) = (0, 0, 0);
    for (g, list) in placements.iter() {
        let preset = (w.lootables().get(g)).is_some_and(|l| !l.entries.is_empty());
        let centre = preset && w.name(g).starts_with("V3SlotPreset_DistributionCentres");
        for p in list {
            assert!(p.count > 0 && p.chance > 0.0 && p.chance <= 1.0 + 1e-9);
            if let Placed::Points { .. } = p.placed {
                points += p.count;
                reached += p.count * usize::from(!p.places.is_empty());
                centres += p.count * usize::from(centre);
            }
        }
    }
    assert!(reached * 2 > points, "{reached} of {points} placed");
    assert!(centres > 4_000, "{centres} points in distribution centres");
    Ok(format!(
        "{} lootables, {reached} of {points} spawn points reach a place",
        placements.len()
    ))
}

/// Every slot names its container, and those of one config stand at the same
/// points: `DropSource::spawn_chance` shares a point's chance out among them.
fn slots(w: &World) -> Outcome {
    let (mut count, mut picky) = (0, 0);
    for (guid, l) in w.lootables().iter() {
        let mut fits = HashMap::new();
        for c in &l.configs {
            let Some(slot) = &c.slot else { continue };
            assert!(c.container.is_some(), "{} has a bare slot", w.name(guid));
            let first = fits.entry(c.entry).or_insert(&slot.fits);
            assert_eq!(*first, &slot.fits, "{}", w.name(guid));
            count += 1;
            picky += usize::from(slot.fits.is_some());
        }
    }
    assert!(picky > 100 && picky < count, "{picky} of {count}");
    Ok(format!("{count} slots, {picky} look at a point's kind"))
}

/// The loot spots of a place are the ones its placements count: a contested
/// zone read by its path, whose slot preset is on the entity around it, and
/// two surface sites, whose presets are inside.
fn spots(w: &World) -> Outcome {
    const CHECKMATE: &str = "objectcontainers/pu/loc/mod/pyro/station/ser/reststop_opendungeon/p2l4_contestedzone.socpak";
    let placements = w.loot_placements();
    let around = placements.around(CHECKMATE);
    assert_eq!(around.len(), 1, "{around:?}");
    let [(checkmate, 1)] = around[0].places[..] else {
        return Err(format!("{:?}", around[0].places).into());
    };
    let root = InteriorRoot {
        slots: around[0].slots,
        ..InteriorRoot::new(CHECKMATE)
    };
    // The graph of the socpak that places it says the same.
    let above = placements.values().flatten();
    let above = above.filter(|p| p.placed != Placed::Entity && p.at(&checkmate) > 0);
    let above: Vec<String> = above.map(|p| p.socpak.clone()).take(1).collect();
    let (graph, _) = ObjectContainers::walk(&w.assets, &above, |_, _, _| Vec::<()>::new())?;
    let ids = graph.placements_of(checkmate).iter();
    let roots: Vec<InteriorRoot> = ids.flat_map(|id| graph.interior_roots(*id)).collect();
    let same = |r: &InteriorRoot| r.socpak == CHECKMATE && r.slots == root.slots;
    assert!(root.slots.is_some() && roots.iter().any(same), "{roots:?}");
    let mut places = vec![(checkmate, vec![root])];
    let systems = w.universe().containers();
    for name in ["UGF_SP_Thaquray", "Outpost_PAF_Stanton2b_Lamina_1"] {
        let sites = systems.iter().filter_map(|(id, p)| {
            let place = p.starmap_guid()?;
            (p.entity_name() == name || w.name(&place) == name).then_some((id, place))
        });
        let site = sites.map(|(id, place)| (place, systems.interior_roots(id)));
        places.push((site.max_by_key(|(_, r)| r.len())).ok_or(format!("no {name}"))?);
    }
    let mut out = Vec::new();
    for (place, roots) in &places {
        let site = LocationInterior::read(&w.assets, roots, 5_000.0)?;
        let spots = w.lootables().spots(&site);
        let mut points = 0;
        for s in &spots {
            let chance: f64 = s.containers.iter().map(|c| c.chance).sum();
            assert!(chance > 0.0, "{s:?}");
            if let SpotAt::Point(i) = s.at {
                points += 1;
                assert!(chance <= 1.0 + 1e-9, "{s:?}");
                assert_eq!(s.transform, site.spawn_points[i].point.transform);
            }
        }
        let counted = placements.values().flatten();
        let counted = counted.filter(|p| p.placed != Placed::Entity);
        let counted: usize = counted.map(|p| p.at(place)).sum();
        assert_eq!(points, counted, "{}", w.name(place));
        assert!(points < site.spawn_points.len() || points == 20);
        out.push(format!("{points} at {}", w.name(place)));
    }
    Ok(out.join(", "))
}

/// Every distribution centre's interior belongs to one centre.
fn distribution_centres(w: &World) -> Outcome {
    let mut centres: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for p in w.loot_placements().values().flatten() {
        if p.socpak.contains("/dc_interiors/") {
            let at = p.places.iter().map(|(g, _)| w.name(g)).collect();
            centres.insert(&p.socpak, at);
        }
    }
    assert!(centres.len() >= 13, "{} centres", centres.len());
    for (socpak, at) in &centres {
        assert!(
            at.len() == 1 && at[0].contains("DistributionCentre"),
            "{socpak} is at {at:?}"
        );
    }
    Ok(format!("{} centres", centres.len()))
}

/// Nyx I's loot takes its place's themes and is split over named outposts.
fn nyx_outposts(w: &World) -> Outcome {
    let placements = w.loot_placements();
    let text = w.locale().hashes();
    let (mut points, mut marked, mut themed) = (0, 0, 0);
    let mut sets: HashSet<&[Guid]> = HashSet::new();
    let mut outposts: HashSet<&str> = HashSet::new();
    for p in placements.values().flatten() {
        if p.themes.is_empty() {
            continue;
        }
        sets.insert(&p.themes);
        if let Placed::Points { .. } = p.placed {
            points += p.count;
        }
        themed += p.count * p.places.iter().map(|(_, n)| n).sum::<usize>();
        marked += p.markers.iter().map(|(_, n)| n).sum::<usize>();
        outposts.extend(p.markers.iter().map(|(id, _)| id.as_str()));
    }
    let named = outposts.iter().filter(|id| {
        let marker = placements.marker(id);
        marker.is_some_and(|m| m.position.is_some() && m.display_name(&text).is_some())
    });
    let named = named.count();
    assert!(sets.len() > 5, "{} sets of themes", sets.len());
    assert!(points > 20_000, "{points} points");
    assert!(marked * 10 > themed * 9, "{marked} of {themed} in one");
    assert!(named > 500 && named * 10 > outposts.len() * 9, "{named}");
    Ok(format!("{marked} of {themed} loot in {named} named places"))
}

/// A near place is a named outpost on the body, in range, and never counts
/// more than the body holds.
fn near_places(w: &World) -> Outcome {
    let star_map = w.locations();
    let mut near = 0;
    for p in w.loot_placements().values().flatten() {
        assert!(p.near.is_sorted_by(|a, b| a.distance <= b.distance));
        for (body, n) in &p.places {
            let here = p.near.iter().filter(|x| x.body == *body).map(|x| x.count);
            assert!(here.sum::<usize>() <= n * p.count);
        }
        for x in &p.near {
            near += x.count;
            assert!(x.distance <= NEAR_RANGE);
            let place = star_map.get(&x.place).ok_or("near place unknown")?;
            let outpost = matches!(
                place.kind,
                LocationKind::Outpost
                    | LocationKind::OutpostInvalidQt
                    | LocationKind::PointOfInterest
            );
            assert!(outpost, "{:?}", place.kind);
            assert!(place.display_name(w.locale()).is_some());
        }
    }
    Ok(format!("{near} loot entities near an outpost"))
}

/// A few known loot holders read right and none is unknown.
fn holders(w: &World) -> Outcome {
    let holders = Holders::build(&w.datacore, w.items(), w.tags(), w.lootables());
    let container = |kind, size| Holder {
        kind: HolderKind::Container(kind),
        size: Some(size),
    };
    let of = |name| -> Result<Holder, String> {
        let guid = w.entity(name)?;
        (holders.get(&guid).copied()).ok_or(format!("{name} is no holder"))
    };
    assert_eq!(
        of("Lootable_Generated_Container_03")?,
        container(ContainerKind::Military, HolderSize::Medium)
    );
    assert_eq!(
        of("Lootable_Container_Small")?,
        container(ContainerKind::Unspecified, HolderSize::Small)
    );
    assert_eq!(
        of("Lootable_Generated_Container_02")?.kind,
        HolderKind::Container(ContainerKind::Medical)
    );
    assert_eq!(of("Corpse_Male_Cave")?.kind, HolderKind::Corpse);
    assert_eq!(
        of("Weapon_Rack_1_Volt_Rifle_Common_001")?.kind,
        HolderKind::Usable
    );
    assert!(holders.values().all(|h| h.kind != HolderKind::Other));
    Ok(format!("{} holders", holders.len()))
}

/// Chances are in (0, 1], a fill's expected count is at least its chance,
/// lists are sorted most likely first, and Nyx I's themes reach the drops.
fn drops(w: &World) -> Outcome {
    let drops = w.drops();
    let mut themed: HashMap<&[Guid], usize> = HashMap::new();
    let mut count = 0;
    for list in drops.values() {
        assert!(list.is_sorted_by(|a, b| a.chance >= b.chance));
        for d in list {
            assert!(d.chance > 0.0 && d.chance <= 1.0, "chance {}", d.chance);
            assert!(d.expected + 1e-9 >= d.chance, "expected {}", d.expected);
            let s = drops.source(d);
            if !s.themes.is_empty() && !s.places.is_empty() {
                *themed.entry(&s.themes).or_default() += 1;
            }
        }
        count += list.len();
    }
    assert!(themed.len() > 5, "{} sets of place themes", themed.len());
    Ok(format!("{} items, {count} drops", drops.len()))
}
