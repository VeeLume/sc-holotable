//! The installed game, loaded once for every check.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use sc_acquisitions::{Acquisitions, ShipSpawns};
use sc_crafting::Blueprints;
use sc_extract::{
    AssetConfig, AssetData, AssetSource, Datacore, Guid, LocaleMap, RecordPaths, ReferenceGraph,
};
use sc_gathering::ProviderLocations;
use sc_items::Items;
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
    blueprints: OnceLock<Blueprints>,
    missions: OnceLock<Missions>,
    ship_spawns: OnceLock<ShipSpawns>,
    acquisitions: OnceLock<Acquisitions>,
    providers: OnceLock<ProviderLocations>,
    bodies: OnceLock<Bodies>,
    waypoints: OnceLock<Waypoints>,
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
            blueprints: OnceLock::new(),
            missions: OnceLock::new(),
            ship_spawns: OnceLock::new(),
            acquisitions: OnceLock::new(),
            providers: OnceLock::new(),
            bodies: OnceLock::new(),
            waypoints: OnceLock::new(),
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
    index!(bodies: Bodies, |w| Bodies::build(&w.assets, w.locations()).expect("the maps read"));
    index!(waypoints: Waypoints, |w| {
        let systems = ObjectContainers::systems(&w.assets, 1).expect("the maps read");
        Waypoints::build(&Universe::join(w.locations().clone(), systems))
    });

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

    /// Every object container's path.
    pub fn socpaks(&self) -> Vec<String> {
        (self.assets)
            .find(|n| n.to_ascii_lowercase().ends_with(".socpak"))
            .map(|e| sc_locations::normalize_socpak_path(e.name))
            .collect()
    }
}
