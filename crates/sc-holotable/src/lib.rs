//! `sc-holotable` — the umbrella prelude crate for the workspace.
//!
//! The recommended public dependency. Re-exports the typed surfaces of the
//! workspace crates behind feature flags, so a downstream consumer pins one
//! tag, names no svarog rev, and selects capabilities with features instead of
//! remembering individual sc-extract leaf flags.
//!
//! ```toml
//! sc-holotable = { git = "https://github.com/VeeLume/sc-holotable.git", tag = "sc-holotable/vX.Y.Z", features = ["missions", "fps-weapons"] }
//! ```
//!
//! Pin a `sc-holotable/v*` tag. A regen of the generated bindings for a new
//! game build ships as one too; the `datacore/*` tags only mark which commit
//! a game build's bindings came from.
//!
//! # Why one crate
//!
//! Depending on the individual crates fails in four recurring ways: several
//! tag pins drift apart on a bump; the `sc-extract` leaf features a crate needs
//! have to be remembered, and forgetting one yields **silently empty**
//! collections, not an error; the svarog rev must match this workspace's pin or
//! type identity across re-exports breaks; and the release-profile override for
//! `sc-extract-generated` has to be mirrored by hand. The umbrella fixes the
//! first three. Profiles are not inherited from dependencies, so a consumer
//! that wants the tuned build still copies the `[profile.*.package]` override.
//!
//! # Features
//!
//! `default = []`. A feature names a capability; each leaf crate enables the
//! `sc-extract` closure it needs by itself.
//!
//! | Feature | Module | Brings |
//! |---|---|---|
//! | `installs` | `install` | install discovery (no svarog, no p4k) |
//! | `extract` | `asset` | `Datacore`, `AssetSource`, `LocaleMap`, snapshots |
//! | `items` / `tags` / `manufacturers` / `resources` / `locations` | same names | the foundational record indices |
//! | `law` | `law` | jurisdictions: contraband, controlled substances, parent links |
//! | `gathering` | `gathering` | resource providers (pulls `locations`) |
//! | `fps-weapons` / `armor` / `ship-components` / `ship-weapons` | `fps_weapons` … | per-item-type base-stat sheets |
//! | `visuals` | `visuals` | render recipes and inventory presentation (orientation, light rig, palettes) |
//! | `vehicles` | `vehicles` | ships and ground vehicles as a loadout calculator sees them: hull, ports, editable loadouts with the fit rule and locks, the power network (power-on, pips, cooling, EM / IR), defence, flight, fuel, quantum travel, weapon power |
//! | `acquisitions` | `acquisitions` | how a player comes by an item or vehicle: sources and mount evidence, obtainable / unobtainable / unknown (pulls `vehicles`, `crafting`, `missions`, `loot`) |
//! | `loot` | `loot` | loot tables of both generations, what their entries pick, and the corpses, actors and world containers carrying them (pulls `items`, `tags`) |
//! | `refining` | `refining` | refining processes and the star-map places with a refinery (pulls `locations`) |
//! | `surface` | `surface` | the ground of planets and moons: its height, kind and colour at any point, the sea, the points that can carry ore (pulls `locations`) |
//! | `prospects` | `prospects` | where the deposits of a planet or moon are on a shard (pulls `gathering`, `mining`, `surface`) |
//! | `travel` | `travel` | leg costs for a ship's drive, detours around bodies, routes across jump links (pulls `locations`, `vehicles`) |
//! | `ui` | `ui` | Building Blocks canvases (HUD layouts): widget trees, text styles and sources, the static layout solve, font styles; opt-in, not part of `foundations` |
//! | `mining-items` | `mining_items` | mining modules and gadgets, and the shared mining modifier types |
//! | `mining` | `mining` | rock properties, breakability, the charge simulation, rock spawns and fracture trees (pulls `resources`, `tags`, `ship-weapons`, `mining-items`) |
//! | `crafting` | `crafting` | blueprints + product stats (pulls `items`, `resources` and all four sheets) |
//! | `missions` | `missions` | missions, encounters, pools (pulls `items`, `tags`) |
//! | `missions-payout` | — | `missions` + aUEC payout estimation; separate because it compiles the deeply nested `gamemode` pools |
//! | `weapons` | `weapons` | legacy combat maths (DPS, heat / capacitor cycles) |
//! | `foundations` | crate root | `Foundations`, `build_foundations`, `HolotableSnapshot` — needs every foundational index |
//! | `all-t1`, `full` | — | aggregators |
//!
//! Adding a feature is non-breaking; removing one is breaking.
//!
//! # Layout
//!
//! - Per-crate modules, each a glob re-export of one workspace crate behind
//!   its feature.
//! - [`prelude`] — the common types in one `use`, including the
//!   `RecordCollection` trait every collection's `get` / `iter` / `len` lives on.
//! - With `foundations`: `build_foundations` fuses every foundational builder
//!   into a single pass over all records, and `HolotableSnapshot` is a
//!   serializable bundle of the cooked indices with a cook-version guard — a
//!   stale snapshot falls back to a rebuild instead of mis-deserializing.

#[cfg(feature = "installs")]
pub mod install {
    //! Install discovery ([`sc_discovery`]).
    pub use sc_discovery::*;
}

#[cfg(feature = "extract")]
pub mod asset {
    //! Asset + DataCore access ([`sc_extract`]): `AssetSource`, `AssetData`,
    //! `Datacore`, snapshots, `RecordPaths`, the bundled-walk API, and the
    //! svarog escape hatches.
    pub use sc_extract::*;
}

#[cfg(feature = "items")]
pub mod items {
    //! Per-entity item metadata ([`sc_items`]).
    pub use sc_items::*;
}

#[cfg(feature = "locations")]
pub mod locations {
    //! Universe locations ([`sc_locations`]) — typed `StarMapObject` surface
    //! with class-CRC resolution and hierarchy.
    pub use sc_locations::*;
}

#[cfg(feature = "tags")]
pub mod tags {
    //! Hierarchical tag tree ([`sc_tags`]).
    pub use sc_tags::*;
}

#[cfg(feature = "manufacturers")]
pub mod manufacturers {
    //! Manufacturer registry ([`sc_manufacturers`]).
    pub use sc_manufacturers::*;
}

#[cfg(feature = "law")]
pub mod law {
    //! Law-system jurisdictions ([`sc_law`]) — `Jurisdiction` records,
    //! what each prohibits and which substances it controls.
    pub use sc_law::*;
}

#[cfg(feature = "resources")]
pub mod resources {
    //! Resource catalog ([`sc_resources`]) — `ResourceType` records,
    //! refining graph, density, volatility, plus the shared
    //! `CargoQuantity` primitive used by sc-crafting.
    pub use sc_resources::*;
}

#[cfg(feature = "weapons")]
pub mod weapons {
    //! Ship / FPS weapons + missiles ([`sc_weapons`]).
    pub use sc_weapons::*;
}

#[cfg(feature = "fps-weapons")]
pub mod fps_weapons {
    //! FPS-weapon base-stat sheet ([`sc_items_fps_weapons`]) — the T1
    //! per-itemtype data source for crafting product stats.
    pub use sc_items_fps_weapons::*;
}

#[cfg(feature = "visuals")]
pub mod visuals {
    //! Item render recipes ([`sc_items_visuals`]) — geometry variant,
    //! material, tint palette, ports, default loadout, and how the inventory
    //! presents an item.
    pub use sc_items_visuals::*;
}

#[cfg(feature = "armor")]
pub mod armor {
    //! Character-armor base-stat sheet ([`sc_items_armor`]) — temperature /
    //! radiation resistance + per-type damage resistance.
    pub use sc_items_armor::*;
}

#[cfg(feature = "ship-components")]
pub mod ship_components {
    //! Ship-component base-stat sheet ([`sc_items_ship_components`]) —
    //! integrity, quantum drive, shield, cooler / power-plant generation.
    pub use sc_items_ship_components::*;
}

#[cfg(feature = "vehicles")]
pub mod vehicles {
    //! Ships and ground vehicles ([`sc_vehicles`]) as a loadout calculator
    //! sees them: hull, ports and an editable [`Loadout`], its
    //! [`PowerNetwork`] with the engineering [`Readout`] and the
    //! [`ShipSignature`], [`Defense`], [`Flight`], [`Quantum`] and each
    //! gun's [`weapon_power`]. In 3D: the [`HullGeometry`] (render mesh and collision shell by damage part, item
    //! placements), the [`Interior`], a loadout assembled for drawing
    //! ([`scene()`]) and the projectile hit model ([`Target`]).
    pub use sc_vehicles::*;
}

#[cfg(feature = "loot")]
pub mod loot {
    //! Loot tables ([`sc_loot`]): [`LootTables`] of both generations with
    //! each entry's picks resolved and their drop chances ([`Odds`]), the
    //! [`Lootables`] that carry them, and where those sit in the world
    //! ([`LootPlacements`]).
    pub use sc_loot::*;
}

#[cfg(feature = "refining")]
pub mod refining {
    //! Refining ([`sc_refining`]): the [`RefiningProcesses`] a refinery
    //! offers, the [`Refineries`] (entity classes that refine) and where
    //! they sit in the world ([`RefineryPlacements`]).
    pub use sc_refining::*;
}

#[cfg(feature = "surface")]
pub mod surface {
    //! The ground of planets and moons ([`sc_surface`]): a body's
    //! [`Surface`] gives the height at any point, the kind of
    //! ground, and the points that can carry a deposit ([`OrePoint`]).
    pub use sc_surface::*;
}

#[cfg(feature = "prospects")]
pub mod prospects {
    //! Deposits of planets and moons ([`sc_prospects`]): [`Prospects`] joins
    //! a body's ground with its provider and rolls, for one shard, the
    //! deposits near a place ([`Prospect`]).
    pub use sc_prospects::*;
}

#[cfg(feature = "travel")]
pub mod travel {
    //! Travel between star-map places ([`sc_travel`]): what a [`Route`]
    //! costs a ship's drive, hop by hop, through the [`Travel`] graph of
    //! places, bodies and jump links.
    pub use sc_travel::*;
}

#[cfg(feature = "ui")]
pub mod ui {
    //! Building Blocks UI as data ([`sc_ui`]): HUD and screen canvases with
    //! their widget trees, text styles and sources, the layout the data
    //! decides, and font styles.
    pub use sc_ui::*;
}

#[cfg(feature = "acquisitions")]
pub mod acquisitions {
    //! How a player comes by an item or a vehicle ([`sc_acquisitions`]):
    //! the [`Source`]s that make it obtainable, where vehicles' stock mounts
    //! it, and its [`Status`].
    pub use sc_acquisitions::*;
}

#[cfg(feature = "mining-items")]
pub mod mining_items {
    //! Mining modules and gadgets ([`sc_items_mining`]) — their mining
    //! modifiers, damage multiplier and activation.
    pub use sc_items_mining::*;
}

#[cfg(feature = "mining")]
pub mod mining {
    //! Mining maths ([`sc_mining`]) — rulesets, elements, a rock's
    //! properties from its composition, a setup's view of it (breakability,
    //! balance throttle), the charge simulation behind our difficulty, and
    //! rock spawns with their fracture trees.
    pub use sc_mining::*;
}

#[cfg(feature = "ship-weapons")]
pub mod ship_weapons {
    //! Ship-weapon base-stat sheet ([`sc_items_ship_weapons`]) — integrity +
    //! gun per-shot damage / mining-laser beam DPS.
    pub use sc_items_ship_weapons::*;
}

#[cfg(feature = "crafting")]
pub mod crafting {
    //! Crafting blueprints ([`sc_crafting`]).
    pub use sc_crafting::*;
}

#[cfg(feature = "gathering")]
pub mod gathering {
    //! Resource gathering ([`sc_gathering`]) — mining / salvage / plants
    //! providers and the `StarMapObject` ↔ provider location join.
    pub use sc_gathering::*;
}

#[cfg(feature = "missions")]
pub mod missions {
    //! Missions / contracts ([`sc_missions`]).
    //!
    //! The `missions-payout` umbrella feature additionally enables
    //! sc-missions' `payout` feature — `UecCurve` + `Mission::estimate_uec`,
    //! backed by the `gamemode` sc-extract pools (GameMode.SC_Default's
    //! uecCurve) instead of hardcoded curve constants.
    pub use sc_missions::*;
}

#[cfg(feature = "foundations")]
mod foundations;
#[cfg(feature = "foundations")]
pub use foundations::{Foundations, HOLOTABLE_COOK_VERSION, HolotableSnapshot, build_foundations};

/// The common types in one `use sc_holotable::prelude::*`.
pub mod prelude {
    #[cfg(feature = "acquisitions")]
    pub use sc_acquisitions::{Acquisition, Acquisitions, ShipSpawns, Status as AcquisitionStatus};
    #[cfg(feature = "crafting")]
    pub use sc_crafting::{
        Blueprint, Blueprints, Categories, Category, CompositionInclusion, Cost, CostContext,
        Duration, GameplayProperties, GameplayProperty, GameplayPropertyModifier, GameplayStat,
        GlobalParams, ItemCost, ModifierValue, Process, ProductStat, ProductStatSource, Recipe,
        RecipeCosts, RecipeResult, Research, ResourceCost, SlotName, Tier, ValueRange,
    };
    #[cfg(feature = "extract")]
    pub use sc_extract::{
        AssetConfig, AssetData, AssetSource, CrcIndex, Datacore, ExtractSnapshot, FontConfig, Guid,
        LocaleKey, LocaleMap, ProcessedSnapshot, RecordCollection, RecordPath, RecordPaths,
        SnapshotMeta, class_crc,
    };
    #[cfg(feature = "gathering")]
    pub use sc_gathering::{
        Cluster, Deposit, GatherableElement, GatheringMode, GroundArea, Provider, ProviderGroup,
        ProviderLocations, Providers,
    };
    #[cfg(feature = "items")]
    pub use sc_items::{Item, Items};
    #[cfg(feature = "armor")]
    pub use sc_items_armor::{Armor, ArmorKind, ArmorStats, DamageResistance, ResistanceEntry};
    #[cfg(feature = "fps-weapons")]
    pub use sc_items_fps_weapons::{Damage, FpsWeaponStats, FpsWeapons};
    #[cfg(feature = "mining-items")]
    pub use sc_items_mining::{MiningGadget, MiningGadgets, MiningModule, MiningModules};
    #[cfg(feature = "ship-components")]
    pub use sc_items_ship_components::{ShipComponentKind, ShipComponentStats, ShipComponents};
    #[cfg(feature = "ship-weapons")]
    pub use sc_items_ship_weapons::{ShipWeaponKind, ShipWeaponStats, ShipWeapons};
    #[cfg(feature = "visuals")]
    pub use sc_items_visuals::{
        Garment, Garments, InventoryView, Outfit, Palettes, Visual, Visuals, ZoneState,
    };
    #[cfg(feature = "law")]
    pub use sc_law::{ControlledSubstanceClass, Jurisdiction, Jurisdictions};
    #[cfg(feature = "locations")]
    pub use sc_locations::{
        Amenities, Amenity, AmenityKind, Bodies, Body, InteriorRoot, JumpLink, JumpLinks, Location,
        LocationInterior, LocationKind, Locations, NestedContainers, ObjectContainers, PadSize,
        Place, Placement, PlacementId, Universe, Waypoint, Waypoints,
    };
    #[cfg(feature = "loot")]
    pub use sc_loot::{
        Drop, DropSource, Drops, Holder, HolderKind, Holders, LootPlacements, LootTable,
        LootTables, Lootable, Lootables,
    };
    #[cfg(feature = "manufacturers")]
    pub use sc_manufacturers::{Manufacturer, Manufacturers};
    #[cfg(feature = "mining")]
    pub use sc_mining::{
        Composition, Compositions, Element, Elements, Entry, Laser, ModifiedRock, Rock, RockTime,
        RockType, RockTypes, Ruleset, Rulesets, Setup, Shape, Shapes, Spawner, Survey,
    };
    #[cfg(feature = "missions")]
    pub use sc_missions::Missions;
    #[cfg(feature = "prospects")]
    pub use sc_prospects::{Prospect, Prospects};
    #[cfg(feature = "refining")]
    pub use sc_refining::{
        Refineries, Refinery, RefineryPlacements, RefiningProcess, RefiningProcesses,
    };
    #[cfg(feature = "resources")]
    pub use sc_resources::{
        CargoQuantity, Density, DensityUnit, Quality, QualityDistribution,
        QualityDistributionShape, QualityLocationOverride, QualityQuantization, Resource,
        Resources, Volatility,
    };
    #[cfg(feature = "surface")]
    pub use sc_surface::{
        Absorption, Air, ColorFilter, ColorFilters, Ecosystem, Ecosystems, FogClearing, FogLayer,
        GroundBox, GroundCover, GroundCoverRecipe, GroundFog, GroundTexture, GroundType, Haze,
        ObjectGroup, ObjectPreset, ObjectPresets, ObjectRecipe, OrePoint, Picture, Sea, Sun, Suns,
        Surface, SurfaceObject,
    };
    #[cfg(feature = "tags")]
    pub use sc_tags::Tags;
    #[cfg(feature = "travel")]
    pub use sc_travel::{
        Hop, HopKind, Plan, Route, Stop, StopId, Tour, TourEnd, Travel, Tunnel, Visit,
    };
    // `Placement` stays in `ui`: the prelude's is sc-locations'.
    #[cfg(feature = "ui")]
    pub use sc_ui::{
        Canvas, Canvases, ColorRole, FontStyle, FontStyles, Rgba, Style, Styles, Widget,
    };
    #[cfg(feature = "vehicles")]
    pub use sc_vehicles::{
        Defense, Flight, FovLimits, ItemportModifiers, Loadout, NetworkParams, PortContainers,
        PowerNetwork, Quantum, ResourceProfiles, ShipSignature, Vehicle, Vehicles,
    };
    #[cfg(feature = "weapons")]
    pub use sc_weapons::{FpsWeapon, Missile, ShipWeapon, WeaponPools, Weapons};

    #[cfg(feature = "foundations")]
    pub use crate::{Foundations, HolotableSnapshot, build_foundations};
}
