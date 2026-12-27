//! The installed game, loaded once for every check.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use sc_acquisitions::{Acquisitions, ShipSpawns};
use sc_crafting::Blueprints;
use sc_extract::{
    AssetConfig, AssetData, AssetSource, Datacore, Guid, LocaleMap, RecordPaths, ReferenceGraph,
    Socpak,
};
use sc_gathering::ProviderLocations;
use sc_items::Items;
use sc_items_ship_components::ShipComponents;
use sc_items_visuals::Visuals;
use sc_locations::{Bodies, Locations, ObjectContainers, Universe, Waypoints};
use sc_loot::{Drops, LootPlacements, LootTables, Lootables};
use sc_missions::Missions;
use sc_tags::Tags;
use sc_vehicles::{PortContainers, Vehicles};

/// The parsed game and every index a check asked for so far.
pub struct World {
    pub assets: AssetSource,
    pub data: AssetData,
    pub datacore: Datacore,
    timings: Mutex<Vec<(&'static str, f64)>>,
    walking: Mutex<()>,
    names: OnceLock<HashMap<String, Guid>>,
    graph: OnceLock<ReferenceGraph>,
    paths: OnceLock<RecordPaths>,
    items: OnceLock<Items>,
    tags: OnceLock<Tags>,
    locations: OnceLock<Locations>,
    tables: OnceLock<LootTables>,
    lootables: OnceLock<Lootables>,
    loot_placements: OnceLock<LootPlacements>,
    drops: OnceLock<Drops>,
    port_containers: OnceLock<PortContainers>,
    vehicles: OnceLock<Vehicles>,
    components: OnceLock<ShipComponents>,
    blueprints: OnceLock<Blueprints>,
    missions: OnceLock<Missions>,
    ship_spawns: OnceLock<ShipSpawns>,
    acquisitions: OnceLock<Acquisitions>,
    providers: OnceLock<ProviderLocations>,
    bodies: OnceLock<Bodies>,
    universe: OnceLock<Universe>,
    waypoints: OnceLock<Waypoints>,
    visuals: OnceLock<Visuals>,
}

/// An index of the [`World`], built when first asked for; checks that need
/// it meanwhile wait.
macro_rules! index {
    ($(#[$doc:meta])* $name:ident: $ty:ty, |$world:ident| $build:expr) => {
        $(#[$doc])*
        pub fn $name(&self) -> &$ty {
            let $world = self;
            self.$name.get_or_init(|| self.timed(stringify!($name), || $build))
        }
    };
}

impl World {
    pub fn load() -> Result<Self, Box<dyn std::error::Error>> {
        let t = Instant::now();
        let install = sc_discovery::discover_primary()?;
        println!("{} v{}", install.channel, install.short_version());
        let assets = AssetSource::from_install(&install)?;
        let data = AssetData::extract(&assets, &AssetConfig::standard())?;
        let datacore = Datacore::parse(&assets, &data)?;
        let world = Self {
            assets,
            data,
            datacore,
            timings: Mutex::default(),
            walking: Mutex::default(),
            names: OnceLock::new(),
            graph: OnceLock::new(),
            paths: OnceLock::new(),
            items: OnceLock::new(),
            tags: OnceLock::new(),
            locations: OnceLock::new(),
            tables: OnceLock::new(),
            lootables: OnceLock::new(),
            loot_placements: OnceLock::new(),
            drops: OnceLock::new(),
            port_containers: OnceLock::new(),
            vehicles: OnceLock::new(),
            components: OnceLock::new(),
            blueprints: OnceLock::new(),
            missions: OnceLock::new(),
            ship_spawns: OnceLock::new(),
            acquisitions: OnceLock::new(),
            providers: OnceLock::new(),
            bodies: OnceLock::new(),
            universe: OnceLock::new(),
            waypoints: OnceLock::new(),
            visuals: OnceLock::new(),
        };
        world.note("parse", t);
        Ok(world)
    }

    fn note(&self, what: &'static str, since: Instant) {
        let took = since.elapsed().as_secs_f64();
        if let Ok(mut t) = self.timings.lock() {
            t.push((what, took));
        }
    }

    fn timed<T>(&self, what: &'static str, build: impl FnOnce() -> T) -> T {
        let t = Instant::now();
        let built = build();
        self.note(what, t);
        built
    }

    /// Run a walk over the maps. One at a time: each uses every core.
    pub fn walk<T>(&self, what: &'static str, walk: impl FnOnce() -> T) -> T {
        // A walk that panicked leaves nothing behind.
        let _one = self.walking.lock().unwrap_or_else(|e| e.into_inner());
        self.timed(what, walk)
    }

    /// What took at least half a second to load, with what it waited for.
    pub fn timings(&self) -> String {
        let mut out = String::new();
        if let Ok(t) = self.timings.lock() {
            for (what, took) in t.iter().filter(|(_, took)| *took >= 0.5) {
                out += &format!("\n  {took:>5.1} s {what}");
            }
        }
        out
    }

    index!(names: HashMap<String, Guid>, |w| {
        (w.datacore.db().all_records())
            .filter(|r| r.type_name() == Some("EntityClassDefinition"))
            .filter_map(|r| {
                let name = r.name()?;
                let name = name.split_once('.').map_or(name, |(_, n)| n);
                Some((name.to_ascii_lowercase(), r.id()))
            })
            .collect()
    });
    index!(graph: ReferenceGraph, |w| ReferenceGraph::from_database(w.datacore.db()));
    index!(paths: RecordPaths, |w| RecordPaths::build(&w.datacore));
    index!(items: Items, |w| Items::build(w.datacore.records()));
    index!(tags: Tags, |w| Tags::build(w.datacore.records()));
    index!(locations: Locations, |w| Locations::build(w.datacore.records()));
    index!(tables: LootTables, |w| LootTables::build(&w.datacore, w.items(), w.tags()));
    index!(lootables: Lootables, |w| Lootables::build(&w.datacore, w.tables()));
    index!(loot_placements: LootPlacements, |w| {
        let lootables = w.lootables();
        w.walk("  its walk", || LootPlacements::cook(&w.assets, lootables))
            .expect("the maps read")
    });
    index!(
        /// 2,000 fills per config.
        drops: Drops, |w| {
            Drops::build(w.tables(), w.lootables(), w.loot_placements(), w.items(), 2_000)
        }
    );
    index!(port_containers: PortContainers, |w| PortContainers::build(&w.datacore, &w.assets));
    index!(vehicles: Vehicles, |w| {
        Vehicles::build(&w.datacore, w.items(), w.port_containers(), &w.assets)
    });
    index!(components: ShipComponents, |w| ShipComponents::build(&w.datacore, w.items()));
    index!(blueprints: Blueprints, |w| Blueprints::build(&w.datacore, w.items()));
    index!(missions: Missions, |w| Missions::build(&w.datacore));
    index!(ship_spawns: ShipSpawns, |w| ShipSpawns::build(w.missions(), w.vehicles()));
    index!(acquisitions: Acquisitions, |w| {
        Acquisitions::build(
            &w.datacore,
            w.vehicles(),
            w.port_containers(),
            w.blueprints(),
            w.missions(),
            w.ship_spawns(),
            w.tables(),
            w.lootables(),
        )
    });
    index!(
        /// From the solar systems of the `MegaMap`.
        providers: ProviderLocations, |w| {
            w.walk("  its walk", || ProviderLocations::cook(&w.assets, w.datacore.records()))
                .expect("the maps read")
        }
    );
    index!(visuals: Visuals, |w| Visuals::build(&w.datacore, w.items()));
    index!(bodies: Bodies, |w| Bodies::build(&w.assets, w.locations()).expect("the maps read"));
    index!(
        /// The star map on the solar systems, one level deep.
        universe: Universe, |w| {
            let systems = ObjectContainers::systems(&w.assets, 1).expect("the maps read");
            Universe::join(w.locations().clone(), systems)
        }
    );
    index!(waypoints: Waypoints, |w| Waypoints::build(w.universe()));

    pub fn locale(&self) -> &LocaleMap {
        &self.data.locale
    }

    /// A record's name without its type; checks may scope by name, the
    /// library never does.
    pub fn name(&self, guid: &Guid) -> String {
        (self.datacore.db().record(guid))
            .and_then(|r| r.name())
            .map(|n| n.split_once('.').map_or(n, |(_, n)| n).to_string())
            .unwrap_or_else(|| guid.to_string())
    }

    /// The entity class with this record name.
    pub fn entity(&self, name: &str) -> Result<Guid, String> {
        (self.names().get(&name.to_ascii_lowercase()).copied())
            .ok_or_else(|| format!("no entity class {name}"))
    }

    /// The `.soc` members of one object container.
    pub fn socs(&self, path: &str) -> sc_extract::Result<Vec<Vec<u8>>> {
        let mut pak = Socpak::open(self.assets.read_data(path)?)?;
        let is_soc = |n: String| n.to_ascii_lowercase().ends_with(".soc");
        (0..pak.len())
            .filter(|&i| pak.name(i).is_some_and(is_soc))
            .collect::<Vec<_>>()
            .into_iter()
            .map(|i| pak.read(i))
            .collect()
    }

    /// What `read` gives for each `.soc` of every `step`th object container,
    /// or the first thing it finds wrong.
    pub fn each_soc<T: Send>(
        &self,
        what: &'static str,
        step: usize,
        read: impl Fn(&[u8]) -> Result<T, String> + Sync,
    ) -> Result<Vec<T>, String> {
        let paths: Vec<String> = self.socpaks().into_iter().step_by(step).collect();
        let next = AtomicUsize::new(0);
        let work = || {
            let mut out = Vec::new();
            while let Some(path) = paths.get(next.fetch_add(1, Ordering::Relaxed)) {
                for soc in self.socs(path).unwrap_or_default() {
                    out.push(read(&soc).map_err(|e| format!("{path}: {e}"))?);
                }
            }
            Ok::<_, String>(out)
        };
        self.walk(what, || {
            std::thread::scope(|s| {
                let workers: Vec<_> = (0..8).map(|_| s.spawn(work)).collect();
                let mut all = Vec::new();
                for worker in workers {
                    all.extend(worker.join().map_err(|_| "a reader panicked")??);
                }
                Ok(all)
            })
        })
    }

    /// Every object container's path.
    pub fn socpaks(&self) -> Vec<String> {
        (self.assets)
            .find(|n| n.to_ascii_lowercase().ends_with(".socpak"))
            .map(|e| sc_locations::normalize_socpak_path(e.name))
            .collect()
    }
}
