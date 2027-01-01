# Changelog

Consumers pin **`sc-holotable/vX.Y.Z`** tags, tracked in this file. Releases
are cut by `.github/workflows/release.yml`, automatically after a bindings
regen merges or by hand ("Run workflow"); it moves `[Unreleased]` into a
dated section, with a *Bindings* subsection per regen. Pre-1.0 convention:
`0.X.0` when the section has Added, Changed, Removed or Deprecated entries
or a regen removed record types; `0.x.Y` otherwise.

**`datacore/<label>`** tags mark the commit whose generated bindings came from
a game build. The same workflow cuts them when a regen merges; they are not
pinned. Both tag kinds are monotonic and immutable.

## [Unreleased]

## [v0.74.0] - 2027-01-01

### Added

- **Groups in a fixed layout (`sc-surface`)**: `Surface::objects` places them too, among them most of microTech's spruces, which were left out. `ObjectPresets::layout` gives the places of a layout, and `SurfaceObject::group` says which group a thing stands with. Compared with four screenshots of microTech's forests.
- **What the game shows from afar (`sc-surface`)**: `ObjectRecipe::cluster` marks one model of all the things of a group, which the game shows in place of them from the level after `ObjectGroup::swap_level` on. `ObjectRecipe::lod_ratio` is how long it keeps the finer models of a thing. Where the levels change follows from the names and values in the files, and was not found in the client.
- **Only some presets (`sc-surface`)**: `ObjectPresets::only` keeps those of the given GUIDs.

### Changed (breaking)

- **`Surface::objects` gives clusters beside the single things (`sc-surface`)**: show one or the other, by `ObjectRecipe::cluster` and the distance, or a forest stands there twice.
- **New fields (`sc-surface`)**: `ObjectGroup::swap_level`, `ObjectRecipe::cluster` and `lod_ratio`, `SurfaceObject::group`. Persisted `ObjectPresets` load without layouts, so cook them again.

## [v0.73.0] - 2026-12-28

### Added

- **Ground heights (`sc-surface`, new crate, umbrella feature `surface`)**: `Surface::read` loads the terrain of one planet or moon, `Surface::height` gives the ground height at any point of it and `Surface::ground` the point itself, both in the body's own frame. It is `None` for gas giants and ArcCorp. `Ecosystems` is the index it needs. Away from buildings it is within 3 cm of the height the client prints, on Pyro VI and Pyro II; Nyx I is up to 1.5 m off. A loaded body holds up to 140 MB, freed when it is dropped.
- **Where the deposits are (`sc-prospects`, new crate, umbrella feature `prospects`)**: `Prospects::build` joins a body's `Surface`, its `Provider` and the `ObjectPresets`; `Prospects::near` gives the deposits around a place on one shard, each with its point, its provider entry, the range of its rock count and, by `Prospect::rock`, the seed `Composition::roll_rock` takes. It needs the entity id the planet has on the shard, which the game log prints. It cannot say whether a rock was mined already, nor where each rock of a deposit stands. Four deposits on Pyro II match; no other body has been checked in the game. Not for Nyx I, asteroids or caves.
- **Ground with odds of its own (`sc-gathering`)**: `Provider::areas` (`GroundArea`, `ElementModifier`), such as Hurston's polluted land, which spawns nothing. Also `GatherableElement::entity_class`, `Cluster::average_size`, and `ProviderLocations::ground_provider`, which tells the provider of a body's ground from that of its ring.
- **The look of planets and moons (`sc-surface`)**: `Picture::read` gives the picture the game's star map wraps around a body, for every planet and moon, and `Picture::uv` where a position lies in it. Close up, `GroundType::color` and `rock_color` are the ground's own colours at any point, not on Nyx I. `Surface::sea` says how high a body's sea stands and whether it is ice. The picture comes through the new `Location::star_map_material`.
- **The ground close up (`sc-surface`)**: `GroundType::texture` says which texture the game draws at a point, such as rippled sand or cracked rock, `Surface::ground_textures` lists the files of each (`GroundTexture`: colour, normals, height, relief), and `Surface::texture_uv` says how they lie on the body. `GroundType::rock_from` is the slope from which bare rock shows instead. The texture is right at 18 spots of one place on Pyro II. `None` on Nyx I.
- **Air and dust (`sc-surface`)**: `Air::read` gives what the game draws the sky and the haze from: the gas and the dust with how much they scatter and swallow (`Haze`), what else is absorbed (`Absorption`) and the fog that lies in low places (`GroundFog`). `Air::transmittance` says how much light is left between two points; on Hurston half is gone after about 3 km. Every planet and moon whose file describes one has it. Not covered: clouds and storms. Not measured in the game.
- **How dense the air is (`sc-surface`)**: `AirDensity::read` gives the air of a planet or moon as the client computes it, and `AirDensity::at` its density at a height, cheap enough for every frame. Within 0.02 kg/m³ of what the game reports in flight over Hurston, Pyro II, Pyro III and Pyro VI. Nyx I has 15 % less in the game than this says, for a reason not known. On bodies without a sea, most moons among them, heights count from the lowest ground (`AirDensity::zero`); none of these was compared on LIVE 5.0, nor were gas giants.
- **What air does to a ship (`sc-vehicles`, `sc-items-ship-components`)**: `Flight::drag` gives how hard air slows a ship flying nose first, and `Flight::thrust_share` how much of its thrust is left, both by the density of the air. They reproduce how a Hermes was slowed over Pyro VI and where it could go no faster; a Centaurus went 2 % faster than they allow. The sheet has the data as `FlightControl::aero_surfaces`, `drag_multiplier` and `thrust_in_air`. Not covered: drag belly or side first, lift, and what turns a ship in air.
- **The colours the game shows (`sc-surface`)**: `Suns::build` gives the sun of each system with the colour of its light and its place; Pyro's is reddish, Stanton's white. `ColorFilters::read` gives the filters the game lays over the picture at a planet or moon, one near the ground and mostly another in orbit, and `ColorFilter::apply` what light looks like through one. Lit by its sun, the ground of Pyro II is within 5 of 255 of three photographs; in white light it is 20 off. How bright a sun is is not given, and filters that change something were not compared with the game.
- **The rocks and plants of planets and moons (`sc-surface`)**: `Surface::objects` places every large rock, tree and shrub around a point as the game does, each with its model, position, turn and size. `min_level` leaves out the small ones, from every shrub (0) to landmarks only (10). Compared with the game at one place on Pyro VI. Left out: groups in a fixed layout, and what grows on river banks. `None` on Nyx I.
- **Grass, pebbles and other ground cover (`sc-surface`)**: `Surface::ground_cover` places every tuft, stone and small shrub around a point as the game does, each a `GroundCover` with its model, material, position, turn and size. `ObjectGroup::ground_cover` lists what a group can grow (`GroundCoverRecipe`). Compared with photographs of one place each on Pyro II and Pyro VI. Not covered: river banks and Nyx I.
- **The ground around buildings (`sc-surface`)**: `Surface::height` includes how places level the ground around them, on every body, so what stands at an outpost stands on it; `Surface::bare_height` is the ground before that. `Surface::objects` leaves out the rocks and plants the game keeps away from buildings, and `Surface::holes` gives the boxes (`GroundBox`) the terrain is open in, such as cave mouths. Reading a surface takes up to a second longer for it. Not read: four changes to the ground of microTech in a format of their own.
- **One thing out of many containers (`sc-locations`)**: `NestedContainers::read` follows object containers into all they nest and keeps what a closure takes from each file, placed in the frame of the roots. `parse_transform` and `compose` make and join the `Transform`s of such files.
- **Object presets (`sc-surface`)**: `ObjectPresets` holds what the game strews on the ground, by the GUID a body names a preset by and with the path records use: `ObjectPreset::groups`, each an `ObjectGroup` of `ObjectRecipe`s.
- **Where ore can be (`sc-surface`)**: `Surface::ore_points` gives the points around a place that can carry a deposit, one per cell of about 600 m, each with the seed `sc_mining::RockSeed::on_surface` takes. Whether a deposit is there depends on the shard (`sc-prospects`). `Surface::ground_type` names the kind of ground and the object preset at a point; it needs a surface read with `Surface::read_with_ground_types`, which holds some 35 MB more. Both are `None` on Nyx I.
- **Chunks of a CrCh file (`sc-extract`)**: `object_container::chunks_of` is public, and `Error::Planet` is new.
- **What a particular rock holds (`sc-mining`)**: `Composition::roll_rock` gives the contents and the quality of one rock that stands on a planet or moon, instead of a typical one. `RockSeed::on_surface` says which rock: the seed of the terrain point its deposit is on, its index in the deposit, and the planet's entity id on the shard, which the game log prints. Twelve rocks scanned on Pyro II match in every percentage and quality. It holds for LIVE 5.0 and with that build's data; asteroid fields, caves and Nyx I are not covered.

### Changed (breaking)

- **`Location` has a new field (`sc-locations`)**: `star_map_material`. Persisted `Locations` load without it, so cook them again.
- **`Flight` and `FlightControl` have new fields (`sc-vehicles`, `sc-items-ship-components`)**: `drag_area` and `thrust_in_air`; `aero_surfaces`, `drag_multiplier` and `thrust_in_air`. Cook persisted `ShipComponents` again.
- **`Provider` and `GatherableElement` have new fields (`sc-gathering`)**: code that builds one by hand has to name `areas` and `entity_class`. Persisted `Providers`, `ProviderLocations` (`COOK_SCHEMA_VERSION` 5) and `HolotableSnapshot`s (`HOLOTABLE_COOK_VERSION` 13) have to be cooked again.

### Changed

- **The game database reads in a sixth of the time (`sc-extract`)**: opening the game's files and `Datacore::parse` take about 6.5 s together instead of 41 s on LIVE 5.0, `ReferenceGraph::from_database` 2.6 s instead of 8.8 s, with the same results. svarog now comes from a fork, `github.com/VeeLume/svarog` at `b8ecc05`: a consumer that names svarog itself has to name that one, or its types do not match those `sc-extract` gives.
- **The map files read faster (`sc-extract`)**: `object_container::decode` builds the tree from the binary instead of writing it out as XML text and parsing that, a third of the time for the same tree. `ObjectContainers::systems`, `LootPlacements::cook` and `ProviderLocations::cook` take about 40 % less processor time. On Windows a program gets them in about half the time again with another global allocator, such as mimalloc.

### Fixed

- **Parts of ship guns (`sc-items-visuals`)**: `Port::helper` is read for ports that attach an entity or a static object too, not for bones only. Barrels, mechanisms, power arrays and ventilation of ship guns were left out of a `Scene` with a `NoPort` note, and `HullGeometry` placed them at the gun's origin. Screens, relays and other items on such ports of a ship are drawn too; some name a helper that the hull does not have, and their `Attachment::offset` is then from the ship's origin. Persisted `Visuals` have to be built again.

## [v0.72.1] - 2026-12-27

### Fixed

- **Which meshes ignore their node (`sc-extract`)**: v0.72.0 went by the wrong flag, so parts of ship guns, some floors and other files with one mesh node were placed without its transform. `MeshGeometry::ignores_nodes` is true now only where the file counts no mesh nodes, and `parse` sets it too.
- **Collision shapes of files with one mesh node (`sc-extract`)**: `PhysicsProxy::node` names that node. It was `None`, although the shape is in the node's frame, so it was placed away from its mesh.

## [v0.72.0] - 2026-12-27

### Added

- **The services of a place (`sc-locations`)**: `Location::amenities` lists what the star map shows for it, and the new `Amenities` says what each entry is: a typed `AmenityKind` (hangars and landing pads with their `PadSize`, docking, clinic, refinery, shops, commodity trading), its display key and icon. These are the game's own lists and not always right: an empty one does not say that the place has nothing, and some name a refinery that is not built. `build_foundations` builds it too, as `Foundations::amenities`; snapshots move to cook version 12.
- **Clips from animation packs (`sc-extract`)**: `ChrParams::read_clip` reads the clip a name plays wherever it is. Many `.caf` files are only in the `.dba` pack that the list names, which the new `ChrParams::databases` holds. Seats whose clip is packed are posed with it now.
- **The port frames of a hull in flight (`sc-vehicles`)**: `flight_frames` is `port_frames` with the engines turned back, for hulls whose file has them turned down.
- **Where a mesh is drawn (`sc-extract`)**: `MeshGeometry::submesh_transforms` places every submesh as the game does, `MeshGeometry::ignores_nodes` says that a `.cgf` is drawn without its node's transform, and `node_transforms` gives every node's place in its file.

### Changed (breaking)

- **Lagrange points have their own kind (`sc-locations`)**: `LocationKind::LagrangePoint`, which came as `Unrecognized("LagrangePoint")` since 5.0, and `LocationKind::OutpostOnInteraction`, which no place uses yet. A `match` over every kind has to name both. Persisted `Locations` have to be built again.
- **`Location` has a new field (`sc-locations`)**: code that builds one by hand has to name `amenities`.
- **`Flight::compute` takes the hull's port frames (`sc-vehicles`)**: what the new `flight_frames` returns, in place of the axes from `port_axes`, which is gone. `Flight::acceleration` and `acceleration_boosted` are `Option`: `None` when the hull does not say which way a thruster points.
- **`MeshGeometry` has a new field (`sc-extract`)**: code that builds one by hand has to name `ignores_nodes`.
- **New fields for how far a thruster swivels**: `Port::pitch` and `yaw` and `Vehicle::animation_database` (`sc-vehicles`), `Thruster::pitch` and `yaw` (`sc-items-ship-components`). Persisted `Vehicles` and `ShipComponents` have to be built again, or their thrusters are held still and their hulls are not posed.

### Fixed

- **Accelerations follow the game's own rule (`sc-vehicles`)**: `Flight` counted each thruster for the one direction it points in at rest, so 60 ships had no thrust sideways and others too much or too little. Now each thruster swivels as far as it and its port allow, counts for every direction it reaches, and the flight controller's scale applies. Ships drawn with their engines turned down (Terrapin, Reliant, Prowler) are taken as they fly.
- **A ship's size can be missing (`sc-vehicles`)**: `Vehicle::bounding_box` is `None` where the record has zeros, as the MOTH's does in 5.0; it was `[0, 0, 0]`.
- **Meshes that ignore their node (`sc-extract`)**: most `.cgf` files with one drawn node are drawn without that node's transform. The docs said to apply it, and `MeshGeometry::bounds` and the places of items on a ship did.

## [v0.71.0] - 2026-12-26

### Added

- **Which records are the same ship (`sc-vehicles`)**: `Vehicle::same_ship_as` names the record this one is an edition of, `None` for a ship of its own. Records are one ship when they agree on what no player can change: hull, career, role, crew and the items in locked ports. The Golem OX, the Fortune and the Freelancer MAX are ships of their own; insurance (`insured_as`) put them under the Golem, the Prospector and the Freelancer. Persisted `Vehicles` name nothing until they are built again.

### Changed

- **`is_editable` follows a port's own `editable` (`sc-vehicles`)**: such a port can be changed even below a locked one, which opens the Fortune's salvage modules, the 100i's missiles, relay fuses, fire extinguishers and weapon racks. `Loadout::check` and `candidates`, and `Mount::editable` in `sc-acquisitions`, follow it.
- **Salvage heads are locked (`sc-vehicles`)**: a port that takes nothing but salvage heads cannot be changed, whatever its flags say. The modules in the head can.

## [v0.70.0] - 2026-12-26

### Added

- **The loot spots of a place (`sc-loot`)**: `Lootables::spots` takes a `LocationInterior` and gives every spot where loot stands or can stand (`LootSpot`): its position in the interior's frame, the lootable, and each container that can stand there with its chance. `Lootable::spawns` does the same for one point's tags, by the rules of the 5.0 client: a point is filled with its config's `initial` chance, and then gets one of the slots that fit its tags, by weight.
- **What is around a socpak (`sc-loot`)**: `LootPlacements::around` names the slot config and the themes that the entities outside a socpak give the loot in it, per place. A contested zone read by its path needs it: its preset is on the entity that places it.
- **Spawn points (`sc-locations`)**: `LocationInterior::spawn_points` has every point where a loot box, plant or mineral spawns, with position and tags (`SpawnPoint`), and `InteriorContainer::slots` the slot config that fills those in it. `ObjectContainers::interior_roots` sets the new `InteriorRoot::slots`; `Placement::slots` and `Site::path` are new with it.
- **How often a container is there (`sc-loot`)**: `LootPlacement::chance` and `DropSource::spawn_chance`. A place's count times it is how many stand there on average.
- **The palette a material brings (`sc-extract`, `sc-items-visuals`)**: `Material::default_palette` reads a `.mtl`'s `DefaultPalette`, and `Palettes::by_path` resolves such a path as the client does (last segment, child, swizzle). `Scene::fill_palettes` gives every part whose record names no palette the one of its material, which the game draws it with; before, those parts had tinted layers without a colour. `Palettes::of_material` is the same for one material, and `Material::of_geometry` reads the material a mesh names. Persisted `Palettes` find nothing by path until they are built again.

### Changed (breaking)

- **`Part` and `Material` have a new field (`sc-items-visuals`, `sc-extract`)**: `Part::palette_from` and `Material::default_palette`; code that builds either by hand has to name it.
- **Areas with a plain slot config count their spawn points (`sc-loot`)**: they counted as one container each, however many boxes they spawn. `Placed::Container` is gone, every area is `Placed::Points`, points that only take plants or minerals are left out, and an area without points places nothing.
- **`SlotWeights::total` is gone, `SlotWeights::fits` is new (`sc-loot`)**: which slots share a draw depends on the point, so take the chance from `DropSource::spawn_chance` or `Lootable::spawns`. `SlotWeights` is no longer `Copy`.
- **`Found` names entities and areas apart (`sc-loot`)**: `Found::Lootable` has only the class, and `Found::Area` has `slots` for `preset`.
- **`InteriorRoot`, `InteriorContainer` and `LocationInterior` have new fields (`sc-locations`)**, and `Site` is no longer `Copy`. Persisted `LootPlacements`, `Lootables`, `Drops` and `ObjectContainers` must be cooked again.

### Fixed

- **The contested zones have their loot (`sc-loot`)**: a place that carries its slot preset itself had its loot counted at the place around it (Checkmate's at the station). `LootPlacements::at` and `DropSource::places` name the zone now.

## [v0.69.0] - 2026-12-26

### Added

- **How a loot box is painted (`sc-loot`)**: `LootConfig::geometry_tags` has the tags a harvestable slot draws its container with. The same box is a medical, weapons or armour box by this tag alone; its name is what `Visual::look` takes. `Lootables` persisted before this load without the tags, so build them again.

## [v0.68.1] - 2026-12-24

### Bindings

- Regenerated from SC 5.0.0-live.13486822 (`datacore/5.0.0-live.13486822`), since `datacore/5.0.0-live.13468618`.

## [v0.68.0] - 2026-12-23

### Added

- **What stands inside a location (`sc-locations`)**: `LocationInterior::read` takes a location's socpaks (`InteriorRoot`) and gives, in one frame in metres, every nested container with its parent, every placed part with the collision shapes of its geometry (also of geometry packed in a socpak), every entity with its class, model, palette, area and links (which button calls which lift, which relay opens which door), and the walkable floors. One location is read at a time and owns its data; a root that cannot be read is an error.
- **The socpaks of a place (`sc-locations`)**: `ObjectContainers::interior_roots` lists the pieces a surface site is built from, in the site's own frame, ready for `LocationInterior::read`. `Placement::rotation` and `Placement::nested_socpak` are new with it; a persisted graph loads without rotations, so cook again.
- **Navigation meshes (`sc-extract`)**: `NavigationMesh::read_all` reads the walkable floor a `.soc` carries, per area and agent type, with its islands.
- **`MeshGeometry::bounds` (`sc-extract`)**: the box around what a geometry file draws, for the width of a door. A door placed without a model has it on its class: `GeometryPaths` in `sc-vehicles`.

### Changed (breaking)

- **`ProxyShape` gains `Sphere`, `Cylinder` and `Capsule` (`sc-extract`)**, which were `Other` before; `triangles` gives them 16 sides. It and `ProxyKind` can be serialized now.

## [v0.67.1] - 2026-12-23

### Fixed

- **Wrong clip names from some `.dba` files (`sc-extract`)**: the clip table was read 4 bytes off, so the first `AnimationClip::name` of many files began with stray bytes, and in a few (Freelancer, Cutter and Sabre animations among them) every clip had its neighbour's name.

## [v0.67.0] - 2026-12-23

### Added

- **Hair under headgear (`sc-items-visuals`)**: `Visuals::scene` draws the hair, beard and stubble variants the worn headgear asks for (a cap under a helmet, `hatHair` under a hat). `Visual::headwear` / `Headwear` say what an item asks, `Headwear::tags` gives the tags for `Visual::look`. Persisted visuals load without it, so cook again.
- **Lamps and probes of an object container (`sc-extract`)**: `ContainerLights::read` lists every `Lamp` and reflection `Probe` a `.soc` places, single or baked into a light group, with its position, turn and authored values.
- **`MeshGeometry::uvs2` (`sc-extract`)**: a mesh's second UV set, which ship markings and macro maps read; empty when it has none and on shape reads.
- **`SubMaterial::glow` (`sc-extract`)**: the strength of the emissive colour, `None` when the material does not say.
- **The material of a placed brush**: `IncludedObject::material` (`sc-extract`) and `Brush::material` (`sc-vehicles`) name the material an object container draws a piece with instead of its own. Persisted interiors load without it.

### Changed (breaking)

- **`Visual`, `MeshGeometry`, `SubMaterial`, `IncludedObject` and `Brush` gain the fields above**; literals add them.
- **`IncludedObjects::parse` fails on a chunk version or record type it does not know** instead of guessing its way past it.

### Fixed

- **Pieces missing from the oldest object containers (`sc-extract`)**: placement records were sized by a guess that failed on some of them (landing pads, surface outposts, derelicts), which lost the pieces that followed. The chunk's version gives the size now, and the record types behind a few garbage pieces in Orison, Levski and rest stops are known. A placement without a geometry is no longer listed.

## [v0.66.0] - 2026-12-23

### Added

- **Slot presets by area (`sc-loot`)**: `Lootable::entries` (`PresetEntry`: name and tags) lists what a slot preset can spawn, `Lootable::entry_for(&tags)` picks one as the client does, and `LootConfig::entry` says which entry a config belongs to.
- **`ObjectContainers::SLOT_SPAWN_POINTS` (`sc-locations`)**: `walk` hands its visitor the socpak member that lists a container's cooked harvestable spawn points, too.
- **Loot themes of a place (`sc-loot`)**: on Nyx I, sectors, clusters and locations add loot themes (faction, wealth, technology, lawfulness) to everything below them. `LootPlacement::themes` and `DropSource::themes` say which apply, so a lootable used under several factions has one placement and one source for each; `Lootables::config_at(config, themes, tables)` is the config under them, `Lootables::theme` / `LootTheme` what a theme does, and `Lootables::context(s)` / `LootContext` / `place_themes` the presets behind it. As the client combines the filters, the slot preset's safety net also removes each faction's own gear there; not checked in game.
- **A map's authored hierarchy (`sc-locations`)**: `ObjectContainers::enclosing(socpak, entity_guid)` walks the entities an entity nests under in its socpak's own tree (`HierarchyNode`, with the `HierarchicalContextualDataPresetRecord` it carries). Nyx I nests its locations and their tiles only there. It is serialized with the graph; one persisted before loads without it, so cook again.
- **Loot per outpost on Nyx I (`sc-loot`, `sc-locations`)**: its outposts share one generic `StarMapObject`, so they are read from the map itself. `HierarchyNode::marker` / `ObjectContainers::markers()` give each location's `MapMarker` (name, position on the planet), `LootPlacement::markers` and `DropSource::markers` say how many of the loot entities are at each, and `LootPlacements::marker(id)` / `markers()` resolve them. `MapMarker::display_name(&locale.hashes())` reads the name ("Covalex Colony N9MT49"); names repeat, the ID does not.
- **`LocaleMap::hashes`, `crc32_ieee` (`sc-extract`)**: text by the hash of its key, as the map files store it.
- **`ObjectContainers::owner_of` (`sc-locations`)**: the outpost, distribution centre or other site a base piece was placed for.

### Changed (breaking)

- **`LootPlacement` and `DropSource` gain `themes` and `markers`**; literals add them.
- **`sc_loot::Placed` gains `Points`** (the spawn points of an area that pick one preset entry), so an exhaustive `match` needs an arm; **`LootConfig` gains `entry`**, **`Lootable` gains `entries`**, **`SecondaryGroup` gains `theme_tags`** and **`SecondaryEntry` gains `ignores`** (a faction theme's own gear skips the flavour weights); literals add them.
- **`LootPlacements::compose` takes `Found`s and the `&Lootables`**.

### Fixed

- **Places of outposts and distribution centres (`sc-locations`)**: `places_of` / `sites_of` gave a piece of an outpost to the planet or moon it stands on, and the distribution centres' layouts to nothing. Both now reach the named outpost or centre, so their loot (`sc-loot`), mining providers and refineries (`sc-gathering`, `sc-refining`) do as well, and `near` is left for loot that stands by itself. A planet or moon that Arena Commander's maps include as well counts once, not up to four times. Persisted graphs need a new cook.
- **`LootTables::build` (`sc-loot`)** took about 25 s in a release build; it looks items up by tag now and takes under a second. `drops` and `shares` are faster too, with the same results.
- **Loot on Nyx I (`sc-loot`)**: its locations counted as one unknown container each; now the spawn points of the tiles below them count, under the location's faction.
- **Loot of an area (`sc-loot`)**: a slot preset's faction, wealth and event themes and its slots' rarity were ignored, and every entry of a preset counted at every place using it. Drops now carry those themes, sit only where spawn points pick their entry, and count the points, including those 5.0's rooms list in a cooked socpak member (distribution centres, Stormbreaker labs, Nyx stations). Loot configs of `SubHarvestableConfigRecord`s a preset names are listed under the preset as well. Themes are ordered by the client's category order.

## [v0.65.0] - 2026-12-22

### Bindings

- Regenerated from SC 5.0.0-live.13468618 (`datacore/5.0.0-live.13468618`), since `datacore/4.10.3-live.13220821+5.0.0-ptu.13461600`. Record types removed: `LootV3SecondaryChoicesMultiLayerRecord`.

### Added

- **Ships missions can spawn (`sc-acquisitions`)**: `ShipSpawns::build(&missions, &vehicles)` holds every vehicle a mission's ship slots can spawn, by `EntityClassDefinition` GUID, each with its `SpawnSlot`s (`mission`, `pool`: how many vehicles the slot chooses from, `ports_unlocked`: the slot carries the `ItemPortsUnlocked` spawn flag, whose effect is not verified in game); `by_mission` is the other side. `Source::NpcSpawn { vehicle }` marks every item in a changeable port of such a ship, and `Acquisitions::mounted_on(&vehicle)` lists what a vehicle's stock carries. The data says which ships are possible, not how likely each is. Example `npc_ship_sources_probe`.
- **What loot sits in (`sc-loot`)**: `Holders::build(&datacore, &items, &tags, &lootables)` classifies every entity a loot config fills (`DropSource::container`) as a `Holder`: `HolderKind` (`Container` with its `ContainerKind` medical / military / unmarked / unspecified, `Corpse`, `Npc`, `Usable` (the weapon racks), `Carryable`, `Other`) and a container's `HolderSize`. From entity tags and the item type; weapons, armor or food contents stand only in record names and are not read. Example `loot_places_probe`.
- **The nearest outpost to loot (`sc-loot`)**: `LootPlacement::near` and `DropSource::near` give, for loot that only reaches a planet or moon, the nearest named place on it with the distance (`Near`, up to `NEAR_RANGE`, 10 km). `ObjectContainers::sites_of` and `places_by_body` (`sc-locations`) are the walks behind it.
- **`sc_missions::TagBag::item_ports_unlocked`** (and the tag's GUID, `ITEM_PORTS_UNLOCKED`).

### Changed (breaking)

- **`sc_loot::LootPlacement` and `DropSource` gain `near`**, **`LootConfig` gains `themes`**; literals add them.
- **`sc-loot` no longer reads 4.10's multi-layer secondary choices**: 5.0 has none, and the bindings dropped the type.
- **`Acquisitions::build` takes `&ShipSpawns`** after `&Missions`: pass `&ShipSpawns::build(&missions, &vehicles)`. `Source` gains `NpcSpawn`, so an exhaustive `match` needs an arm, and an item only such ships carry now reads `Status::Obtainable` instead of `Unknown`.

### Fixed

- **MDC and Ursa Medivac are player vehicles again (`sc-vehicles`)**: on 5.0 they were listed as `Listing::Variant`, since they now explode from hull damage, which marked an AI template. It only does when the base vehicle does not explode as well.
- **Loot themes (`sc-loot`)**: 5.0 moved rarity and weapon type out of the loot configs into themes (`LootThemeRecord`), which were ignored, so on 5.0 LIVE drops and chances came out as if every rarity were equally likely. `LootConfig::pool_filter` and `secondary` now include those of the config's `themes`, as the 5.0 client combines them. A pool filter sequence that starts with an `Additive` step starts from that step's items, not from the whole pool.

## [v0.64.1] - 2026-12-18

### Bindings

- Regenerated from SC 4.10.3-live.13220821 + 5.0.0-ptu.13461600 (`datacore/4.10.3-live.13220821+5.0.0-ptu.13461600`), since `datacore/4.10.3-live.13220821+5.0.0-ptu.13381898`.

## [v0.64.0] - 2026-12-10

### Added

- **Bent widgets in `sc-ui`**: `Curve` (`radialTransform`: `fraction`, the part of a full circle the widget's length bends through; `axis` as `CurveAxis`; raw `conic_slant`). The layout stays the flat rect. The mining charge arc (`f` 0.26, a chord of 0.892 of its flat height) agrees with sc-screenscan's traced 0.88; the throttle and extraction arcs are 0.25. `hud_component_dump` prints it.
- **Runtime values and colours in `sc-ui`**: `ValueExpr` folds the number, integer and boolean nodes of a binding graph (variables, component parameters, arithmetic, clamp, round, comparisons, and/or/not, selects, `Classify` for integer-from-number-compare) and evaluates them (`ValueExpr::eval` against the caller's variables). It is the whole computation behind a formatted number (`Operand::expr`), what picks a `TextExpr::Choice` (`selector`), and the selector of a fill colour binding (`Widget::fill`: `ColorSource::Switch` of `ColorValue`s, a solid colour or a style `ColorRole`; `ColorSource::pick`). `TextStyle::color` is a text widget's own colour. Read from the LIVE 4.10 scan panel: the shown instability (and resistance) is the deposit's value times the laser's modifier while fracturing within its zero-damage range, and its colour is green / `Bright` / `Critical` as that value is below / equal to / above `depositinstabilityunmodified`; the beam-off 13.77 and beam-on 18.60 readings of one rock evaluate to `Bright` and `Critical` (`text_source_dump`).
- **Where a text field's text is laid (`sc-ui`)**: `TextFields::label(&layout)` lays the standard text field canvas's text widget into a field's solved rect: from the field's top-left, its full width, as tall as its lines, aligned by the field's own alignment (passed in as parameters). The field's `labelProperties` anchor and scale are not read by that canvas; glyph placement inside a line is font metrics and stays the caller's. `TextFields::resolve` now fills `word_wrap` from that canvas (on). `hud_component_dump` prints the label boxes, `textfield_canvas_dump` the canvas and its bindings.
- **The player's settings (`sc-discovery`)**: `Installation::profile()` reads the default profile's `attributes.xml` (`Installation::profile_path`) into `Profile`: vertical `fov` as set on the slider, `width` / `height`, `aspect_modifier`, `window_mode`, `head_tracking_source`, `shake_scale`, `g_force_head_bob_scale`, and every attribute raw (`Profile::attribute`, `Profile::attributes`). `Installation::language()` is `g_language` from `user.cfg`. New `Error::ProfileUnreadable`. Example `profile`.
- **The active language's text and fonts (`sc-extract`)**: `LocaleMap::read(&install, &assets, language)` takes the loose `data/Localization/<language>/global.ini` when one exists (sc-langpatch's override), else the archive's copy; `LocaleMap::parse_any` reads either encoding the game reads (UTF-8 with BOM, UTF-16 LE). `FontConfig::read(&assets, language)` gives the language's own font map where the archive ships one (the four CJK localizations), else the shared one. Example `active_locale`.
- **The rendered FOV (`sc-vehicles`, `sc-items-visuals`)**: `Seat::fov` is the seat's request (`SCItemSeatParams.seatFOV` → `FovRequest { fov, mode: FovMode }`; LIVE 4.10: 60° `ApplyIfBigger` on 419 of 614 seats). `FovLimits::build(&datacore)` reads `ActorFOVViewParams.FOVGlobalSettings` (vertical 54–84, lerp speed), pinned by GUID because no record references it, and `FovLimits::rendered(player, request)` applies the executable's rule: the larger of the player's FOV and an `ApplyIfBigger` request, clamped to the limits (`None` for the modes no seat uses). In the umbrella prelude. Example `seat_fov_probe`.

### Changed (breaking)

- **`sc_ui::Widget` gains `curve: Option<Curve>`.** Code building a `Widget` literal adds `curve: None`.
- **`sc_items_visuals::Seat` gains `fov: Option<FovRequest>`.** Code building a `Seat` literal adds `fov: None`.
- **`sc_ui` bindings carry their computation.** `Operand` gains `expr: ValueExpr`, `TextExpr::Choice` gains `selector: ValueExpr` (a pattern `TextExpr::Choice { options }` becomes `TextExpr::Choice { options, .. }`), `Widget` gains `fill: Option<ColorSource>` and `TextStyle` gains `color: Option<ColorValue>`; literals add them.

### Fixed

- **`sc-ui` reads a text field's value binding.** A text field's value is bound to its `ParamInput0`, the component parameter the standard text field canvas draws as its text, not to `Text`, so `Widget::content` showed only the static label. It is now `TextSource::Bound` with the number format: the mining HUD's laser throttle (`laserthrottle`, 0 places + `%`), extraction speed (`extractionthroughput`, 2 places) and cargo (`currentCargo / maxCargo SCU`, 2 places), re-proved by the `textfield_binding_probe` example. Text fields with a canvas of their own keep their label. `TextFields::build` warns if the standard canvas stops drawing `ParamInput0`.
- **`sc-ui`: a text widget without a font style has an `Unresolved` font**, not an `Inline` `None`. Nothing read decides it: the widget, its canvas's embedded, default and brand styles, its style record and the hosting dashboard set no font for untagged text (the mining laser panel's `title_fracture`, `title_extract`, `MiningLaser-CurrentRange-Value`).

## [v0.63.1] - 2026-12-09

### Bindings

- Regenerated from SC 4.10.3-live.13220821 + 5.0.0-ptu.13381898 (`datacore/4.10.3-live.13220821+5.0.0-ptu.13381898`), since `datacore/4.10.3-live.13220821+5.0.0-ptu.13273298`.

## [v0.63.0] - 2026-12-03

### Added

- **Style colours (`sc-ui`)**: `Styles` (every `BuildingBlocks_Style` record, by GUID, with `StylesBuilder`) of `Style`, whose `color(ColorRole)` / `colors()` give the style's palette as `Rgba` (`hex()` → `#FF9E39`). `ColorRole` is `BB_ColorStyle` in the order a style lists its 17 colours (Base, Positive, … ContactParty, … MissionObjectives); shared colour records (`c_default_contact_party`, …) are followed. A ship's MFD and HUD colours are its manufacturer's brand style: `styles.get(manufacturer.ui_style.as_ref()?)`. Drake's `S_DRAK_HUD` reproduced to the digit by the `manufacturer_colors` probe; the role order is read from the data, not yet checked against a screenshot. In the umbrella prelude.

### Changed (breaking)

- **`sc_manufacturers::Manufacturers::by_code` returns `&[Guid]`, every record with that code.** Codes are shared (`MIS`: MISC, MISC_ENV, MRAI, MRAI_2025; `RSI`: RSI, RSI_2025; `GAM`: GAMA, GAMA_2026), so the old `Option<&Manufacturer>` returned an arbitrary one; an empty code now matches nothing. Write `m.by_code(code).iter().filter_map(|g| m.get(g))` where `m.by_code(code)` was. To find one ship's manufacturer, follow its `Vehicle::manufacturer` GUID instead. `HOLOTABLE_COOK_VERSION` is 11: v10 snapshots no longer load.

## [v0.62.1] - 2026-11-30

### Fixed

- **`sc_ui::Surface::stage` docs: the flight HUD stage faces along the ship, not the view.** It sits 1 m from the eye and follows the eye's position, but free look turns the view, not the stage. Build the stage with free look centred (`Camera::along` the pilot seat's sit frame, or `Camera::forward_view`) and, for a turned head, project its boxes with the turned camera at the same eye. Measured with the head turned 44° in the Golem: 8–14 px from this model, ~950 px from a view-locked stage. No code changed; the docs called the stage camera-locked.

## [v0.62.0] - 2026-11-29

### Added

- **The pilot's eye from data (`sc-vehicles`)**: `Pilot::read(&assets, Body::Female | Body::Male)` reads a body's skeleton and clips once; `Pilot::eye(&assets, seat_placement, &visuals)` gives the `Eye` of a player seated there: `HeadCam` in the seat's flying idle (routed through the player's Mannequin database by the seat's control template and class tag), placed in the seat's sit frame, with the view direction and the idle's sway. `Eye::at_fov` applies the camera's FOV pull-back read from the executable. Against `r_DisplayInfo` the eye sits 1.9–2.6 cm ahead and within 1 cm in height on the Hyun, Golem and MOTH (5.1 cm ahead, 2.6 cm up on the Constellation Mk5), which widens the mining titles 3–4%. `hud_eye_probe` and `hud_card_probe` use it.
- **`sc_extract::AnimationDatabase::sub_databases`** (`<SubADB>` routes: tags, file, fragment ids; a routing-only database now parses) and **`ChrParams::wildcards` / `ChrParams::wildcard_clips`** (a skeleton's `name="*"` entry: every `.caf` under its `#filepath`, by file stem).

### Changed (breaking)

- **`sc_items_visuals::Visual::actor_bone` becomes `Visual::seat: Option<Seat>`**: the seat's actor bone, control template and Mannequin class tag. Read `visual.seat.as_ref()?.actor_bone` where `visual.actor_bone` was; code building a `Visual` literal writes `seat: None`.

## [v0.61.0] - 2026-11-29

### Added

- **`sc_ui::Camera::along`**: a camera looking along a frame's +y (its +z up), such as the pilot seat's `Placement::sit`: the pilot's view with free look centred. The GAMA Hyun's seat rests 0.96° nose-down, which moves its mining titles 20–25 px against a level view; through the seat's frame they land within 4–6 px of the screenshots at FOV 60, 63 and 84 (`hud_card_probe`).

### Changed (breaking)

- **`sc_items_visuals::Visual` gains `actor_bone`** (`SCItemSeatParams.actorAttachment.boneName`, the node a seated character attaches to). Code building a `Visual` literal adds `actor_bone: None`.
- **`sc_vehicles::Placement` gains `sit`**: for a seat, the actor bone's frame in the ship frame, in the seat's seated pose. Code building a `Placement` literal adds `sit: None`.

## [v0.60.0] - 2026-11-29

### Fixed

- **`sc-ui` sizes `PercentOfWidth` / `PercentOfHeight` against the widget's own other axis** (an aspect lock), not the parent's: a height of 0.77 `PercentOfWidth` is 0.77 of the widget's own width. Naming the axis being sized, they still take the parent's. The player lens's AR stage (`H_HUD_Vehicle_Ports`) now lays out (it sized to zero height before); the `hud_ar_stage_probe` example re-proves its scale against screenshots in four ships.

### Added

- **Mannequin animation setup in `sc-extract`**: `ChrParams` reads a geometry's `.chrparams` (clip name → `.caf`, `ChrParams::path_for` finds it next to the geometry) and `AnimationDatabase` a Mannequin `.adb` (`Fragment`s by id, fragment tags and tags, each layer's `FragmentClip`s with their playback speed; `AnimationDatabase::record_path` resolves an entity's `AnimationDatabase` value). `AnimationClip::pose_nodes` poses a rigid `.cga` node tree with a clip at a frame; `MeshNode::controller_id` is the CRC-32 of the node name a `.cga` clip keys its channels by.
- **`sc_vehicles::Displays`**: per entity class, the Building Blocks canvases its `UIBuildingBlocksEntityComponentParams` render layers name (`Display::views`: layer, view name, canvas GUID). A ship's HUD projector names its HUD root canvas, so `HullGeometry` placements plus `Displays` place every HUD card in the ship.
- **Screen boxes in `sc-ui`**: `Camera` (a pinhole at the eye with the rendered vertical FOV and the viewport) and `Surface` (a canvas laid on a flat rectangle in the world) turn a solved layout into screen-pixel boxes (`Surface::boxes`, `Surface::project`). `Surface::stage` is the player lens's AR stage 1 m ahead of the camera, which carries the flight HUD; `Surface::card` is the canvas a ship HUD card hosts, placed from the card widget: centred on it at its `position.z`, the canvas's design width spanning the card's `scale` in metres (the card's own size does not scale it). `Surface::hosted_card` finds the card around a canvas that `Canvases::hosted` lists for a HUD root and builds its surface from the projector's placement. The `hud_card_probe` example (sc-vehicles) projects the Golem's and Hyun's mining titles from the projector's typed canvas reference to within 1.1% of their measured spacing. Not modelled: where each flight HUD block sits in the stage's runtime flex row, and a per-seat vertical offset of the flight HUD.

### Changed (breaking)

- **`sc_ui::Frame` gains `z`**: the third component of the widget's `position` plus `positionOffset`'s, its place along a 3D scene's depth axis (`card_Mining` sits 0.1 m towards the pilot). Code building a `Frame` literal adds `z: 0.0`.
- **`sc-ui` applies widget `scale`**: a widget's scale acts about its pivot point on the widget and everything inside it, so `Layout` placements (and `Hosted` frames) are in canvas pixels with every scale on the way applied. `Layout` gains `scale`, the accumulated factor; a canvas hosted with `CanvasSizing::Size` is laid out at its host's unscaled size. The mining dashboards' `rootcontainer` (0.875 Golem, 0.85 Hyun) now moves their titles (Golem LASER RANGE / CHARGE LEVEL 525 px apart instead of 600). Code building a `Layout` literal adds `scale: [1.0, 1.0]`.
- **`sc_items_visuals::Visual` gains `animation_database`** (`SAnimationControllerParams.AnimationDatabase`). Code building a `Visual` literal adds `animation_database: None`.
- **`HullGeometry` places seats in their seated pose**: a seat whose Mannequin database has a `SeatState` fragment tagged `Retract` is posed at that clip's end (its start when played backwards) before its helpers place its children. The GAMA Hyun's seat geometry is bound in its boarding pose; seated, its HUD projector moves from 4.5 m above the sitter to 0.75 m ahead of the eye.

- **`sc_vehicles::HullGeometry::read` takes `&Visuals`** (after `vehicles`) and places each item where its port puts it: the helper node and offset the holder's `SItemPortDef.AttachmentImplementation` names, and the item's own `ItemOffsetHelperName` helper, instead of the node named after the port at zero offset. Ports naming no helper (every hull port) keep the old rule. Fixes items whose helper is named differently from their port (the Prospector's HUD projector sat at the seat origin, 1.2 m from its helper `Screen_UI_HUD`; the Golem's attaches to `hud_plane`, turned 90°). Callers build `sc_items_visuals::Visuals::build(&datacore, &items)` and pass it.

## [v0.59.0] - 2026-11-28

### Added

- **`sc-ui`: Building Blocks UI as data** (umbrella feature `ui`, module `ui`; opt-in, not part of `foundations`). `Canvases` reads every `BuildingBlocks_Canvas` (HUD panels, screens) as a widget tree with stable paths (`Base/ScanResults/Mass_Holder/Mass_Result`), raw geometry and the layout the data decides (`Layout`: a `Placement` — `Solved` / `Anchored` / `Runtime` — plus a `Repeat` for list templates; anchors, pivots, percent sizes, flex lines and wrapping lists). Text widgets carry a `TextStyle` (font style, px, case, alignment, spacing, kerning, each with its `Provenance`) and a `TextSource`: a fixed loc key, or the folded binding graph (`TextExpr`: number formats with places and separators, suffix combines, choices such as the difficulty labels). `TextFields` resolves text-field presets through the standard text-field canvas, by default and per brand (Drake HUD labels: Audimat Mono 26 px, letter spacing 2). `FontStyles` reads the font style records. `Canvases::hosted` lists the canvases a screen nests, each with its frame on the 2D screen it is drawn on. The `hud_layout_probe` example re-proves the mining scan panel against Starlume's measured rows.
- **`sc_extract::FontConfig`** parses `FontConfig.xml`, the Scaleform alias → font face map (`$Text1Bold` → `Blender Pro Bold`), with the paths of the font map and movie, per localization too.

### Changed (breaking)

- **`sc_manufacturers::Manufacturer` gains `ui_style`**: the manufacturer's Building Blocks brand style (Drake: `S_DRAK_HUD`), the brand its ships' HUD text fields are styled under (`sc_ui::TextFields::resolve`). Code building a `Manufacturer` literal adds `ui_style: None`.

## [v0.58.3] - 2026-11-25

### Bindings

- Regenerated from SC 4.10.3-live.13220821 + 5.0.0-ptu.13273298 (`datacore/4.10.3-live.13220821+5.0.0-ptu.13273298`), since `datacore/4.10.3-live.13220821+5.0.0-ptu.13248297`.

## [v0.58.2] - 2026-11-21

### Changed (breaking)

- **`Mission::grants_completion_tags` carries what each grant adds.** It is now `Vec<CompletionTagGrant { tag, count }>` instead of `Vec<Guid>`; read `.tag` where you used the GUID. A `PrereqView::CompletedContractTags` gate's `required_count` is in the same unit as `count`, so it is tag points, not runs: Foxwell's ambush ladder grants +1 per run, CleanAir's Alliance Aid missions +150 to +675, and grantors of one tag can add different amounts. Entries are kept as authored, one per grant, no longer deduplicated. The `completion_tag_grants` example prints grants next to the gates that ask for them.

## [v0.58.1] - 2026-11-21

### Bindings

- Regenerated from SC 4.10.3-live.13220821 + 5.0.0-ptu.13248297 (`datacore/4.10.3-live.13220821+5.0.0-ptu.13248297`), since `datacore/4.10.3-live.13165946+5.0.0-ptu.13228337`.

## [v0.58.0] - 2026-11-21

### Bindings

- Regenerated from SC 4.10.3-live.13165946 + 5.0.0-ptu.13228337 (`datacore/4.10.3-live.13165946+5.0.0-ptu.13228337`), since `datacore/4.10.3-live.13165946`. Record types added: `AutoSpawn`, `AutoSpawns`, `ContractScopeGlobalParams`, `EncounterIndex`, `FactionIdentity`, `HierarchicalContextualDataPresetRecord`, `LootThemeRecord`, `MissionLocationClass`, `MissionLocationClasses`, `MissionLocationFunction`, `MissionLocationFunctions`, `MissionLocationSize`, `MissionLocationSizes`, `NPCArchetype`, `NPCClassPool`, `StarMapPreset`.

### Changed

- **Bindings cover LIVE 4.10.3 and PTU 5.0 at once.** `sc-extract` reads both builds with the same types, so apps built on this release keep working when 5.0 reaches LIVE. A type, field or poly variant that 5.0 no longer has, or that no 5.0 record uses, is `#[deprecated]` with the build in the note; expect deprecation warnings where you read one. Two fields changed type between the builds and now take a shape enum (`{Struct}_{field}`): `SFlashlightParams::light_cookie` and `SFlashlightSplitParams::light_cookie` (material in 4.10, texture in 5.0). `CraftingQualityLocationOverride::location_override_list` and `SInteractionState::state_auto_change` now hold the base's `…Ptr` poly enum. `sc_extract::generated::metadata::GENERATED_BUILDS` lists the covered builds, and `Datacore::parse` logs them.
- **`sc-resources`: location quality overrides read through the 5.0 poly entry.** No change in the result on LIVE; an entry of an unknown subtype is skipped with a `warn!`.

## [v0.57.0] - 2026-11-17

### Added

- **`sc-loot`: `Drops`, where every item drops.** `Drops::build(&tables, &lootables, &placements, &items, runs)` simulates every lootable config once per container it fills and indexes the results by item. `drops.get(&item)` lists `Drop { source, chance, expected }`, most likely first, where `chance` is the chance one fill yields the item. `Drops::source(&drop)` gives the `DropSource`: the lootable, the config index, the container entity and its capacity, and the `StarMapObject`s it sits at with counts (empty for NPC, mission, event and underground-facility loot). On LIVE 4.10 at 2,000 fills it takes about 6 s and covers 3,729 items, 3,650 of them placed on the star map. Probe `examples/drops_probe.rs`.
- **`sc-mining`: `Spawner::time` and `RockTime`, how long a setup takes per rock.** For a rock type it gives the simulated time to the first fracture with a `Player` (quantiles, plus the share that timed out), the setup's extraction rate in SCU/s and each collectable rock's SCU over that rate. Further cracks on pieces, flying between rocks and scanning are not counted. Example: the Golem with the Pitman (Focus III + Rieger-C3) on common iron asteroids takes a median 44 s to fracture and 98 s to extract. These are simulated numbers, not timed in game (`mining_spawn_probe`).

### Changed

- **`sc-missions`: `Mission::time_to_complete` is documented as the duration the payout assumes.** A Calculated reward is the difficulty's hourly rate times these minutes. `uec_validate` reproduces 18 of 19 SCMDB payouts and builds again; the new probe `mission_time_budget` shows the spread.

## [v0.56.0] - 2026-11-17

### Added

- **`sc-gathering`: `Site::anchors` and `Site::ring` (with `Ring`).**
  - `anchors` lists the named places up a site's containment chain, nearest first. The first one in `Waypoints` is where quantum travel gets closest. On LIVE 4.10 that reaches 163 sites with no quantum target of their own, most of them private mining claims under a Lagrange point.
  - `ring` is the field's own shape when it's an `AsteroidRing` entity (`SAsteroidRingComponentParams`: inner and outer radius, depth). `Ring::contains` tests an offset against it.
  - A star-resolved site with a ring also gets the named places inside the ring as `markers`. The Aaron Halo (19.60–21.39 Gm, 10 Mm deep) now marks the Wikelo Emporium Selo Station and CRU L2.
  - What's still unreachable by quantum travel: Nyx's QV Extraction Stations, which have no target above or beside them. `COOK_SCHEMA_VERSION` 4. Probe `examples/entry_markers_probe.rs` (census of how quantum travel reaches every site).

## [v0.55.0] - 2026-11-17

### Added

- **`sc-gathering`: `ProviderLocations::sites_of(provider)` and `Site`.** These list every placement that carries a provider, with the place it resolves to and its system-global position. Ring and belt fields in unnamed segments resolve to their system's star, which quantum travel can't target. For those, `Site::markers` names the places in the same segment, where a run starts. On LIVE 4.10 the Glaciem Ring's markers include Levski, and the Keeger Belt's include the People's Service Stations. The Aaron Halo's field sits outside any segment and has none. Intersect the markers with `Waypoints` for quantum targets, and take the union over a provider's sites. `COOK_SCHEMA_VERSION` 3. Probe `examples/entry_markers_probe.rs`.
- **`sc-vehicles`: resource holds, `Storage::holds` and `Storage::capacity_for(&Resource)`.** A `Hold` is a loadout item with a `ResourceContainer` that isn't a fuel tank: a mining pod, a salvage hold. `capacity_for` sums the holds that accept a resource, by the resource itself or by one of its groups. LIVE 4.10 stock: Prospector 32 SCU of ore (4 pods of 8), MOLE 96 (8 of 12; stowed pods hold 0), Golem 32 (2 of 16), ROC 1.2, ROC-DS 3.4; Reclaimer 448 SCU of salvage, Vulture 16. Probe `examples/ore_holds_probe.rs`.
- **`sc-resources`: `ResourceContainer` and `Resource::groups`.** `ResourceContainer` is what a container holds and takes: capacity, included and excluded resources and groups, `accepts(&Resource)` and `scu()` (rounded to µSCU). `Resource::groups` lists every `ResourceTypeGroup` that holds the resource, directly or through a sub-group.
- **`sc-items`: `Item::resource_container`.** It holds the item's `ResourceContainer` component; sc-items now depends on sc-resources.

### Changed

- **`sc-holotable`: `HOLOTABLE_COOK_VERSION` 10.** v9 snapshots lack `Resource::groups` and `Item::resource_container`; they are rejected and rebuilt.

## [v0.54.0] - 2026-11-16

### Fixed

- **`sc-locations`: Pyro positions are now in the game's frame.** `pyrosystem.xml` turns the whole system by −85.23° about Z (the `pyrostar` child's `rot`), and the entity `Pos` values don't include that turn. `ObjectContainers::global_position` (and with it `Place::global_position`, `Waypoint::position` and `Body::position`) now applies the top-level child's rotation of a system container, found by the GUID in each child's `label`. Pyro was off by 85.23° in bearing before; it now matches starmap.space to within about 1e-8 of the distance, the same as Stanton. Distances within a system, and so every `sc-travel` cost, are unchanged. Stanton and Nyx have no rotated root.

### Added

- **`sc-locations`: `Placement::entity_guid()`.** Returns the entity's `EntityCryGUID`, the key starmap.space uses for its containers and POIs. Probe `examples/starmap_bodies.rs` compares every system-level container with starmap.space's list (92 of 94 join) and asserts the positions agree.

## [v0.53.0] - 2026-11-16

### Added

- **`sc-locations`: `Bodies` / `Body`, every planet and moon with its geometry.** Fields: the `StarMapObject` GUID, the object container (`short_id()` gives `stanton1a`, an id only, never a join), system, system-global centre, `radius` (`planetRadius`), `rotation_period_h` (`planetRotationSpeed`), `axis` (`planetAxis`), `atmosphere_height` in metres (the body `.ale`'s `AtmoHeight`) and the star map's quantum radii. Each body container is joined to its `StarMapObject` through the system container's placement, never by file name. `Body::om_radius()` is `sqrt(2) * obstructionRadius + 10 km`. The game derives the orbital markers rather than storing them; this formula reproduces Murphy's Navigation Tool to within 50 m on 25 bodies. `Body::orbital_markers()` gives OM-1 to OM-6 in the body frame. Built with `Bodies::build(&AssetSource, &Locations)`; 28 bodies on LIVE 4.10. The spin phase is not in the data and stays the caller's.
- **`sc-locations`: `JumpLinks` / `JumpLink { entry, exit }`, which jump point leads to which.** It is read from each jump point's `jumpGateSuperGuid` and joined by `EntityCryGUID` to the target system's placement and its `StarMapObject`. Built with `JumpLinks::build(&AssetSource)`. On LIVE 4.10 there are 6 links, every one with a link back: Stanton–Pyro, Pyro–Nyx, and the temporary Stanton–Nyx link at the Magnus and Castra sites. Whether a link is open is not in the data.
- **`sc-locations`: `Waypoint::anchor` and `Waypoint::local`.** These hold the system-level place a waypoint is authored under (the body an outpost or station sits on) and its exact offset in that place's frame. `Waypoints::distance` is now exact between two places under one anchor and between a place and its anchor. Also new: `Place::anchor()` and `ObjectContainers::anchor_frame()`.
- **`sc-locations`: `QuantumTravel` gains `arrival_point_detection_offset` and `sub_point_radius_multiplier`.** Both are passed through raw; neither scales the orbital markers.
- Probe `examples/travel_data.rs` re-proves all of the above on the installed build.
- **`sc-travel`: new domain crate for travel between star-map places.** `Travel::build(&Datacore, &Waypoints, &Bodies, &JumpLinks)` gathers the graph; it is serde, so it can be cached per build. `Travel::leg(from, to, &Quantum)` costs one trip within a system:
  - a direct quantum hop when the line is clear;
  - a detour through the blocking body's orbital markers when another body's `obstructionRadius` is in the way;
  - a spline hop between two places on one body.
  
  `Travel::path(from, to, &Quantum, usable)` finds the fastest route across systems through the jump links the caller marks `usable` (`|_| true` for all). This is the caller's choice, not the in-game opening of a jump point: the data can't say whether a link such as the temporary Stanton–Nyx one exists right now. Opening a jump point (alignment and tuning) is not in the tunnel time yet: the data has the rates but not how they combine into seconds. A `Route` is a list of `Hop`s (`Quantum` / `Spline` / `Tunnel`), each with metres, seconds, cooldown, quantum fuel and an `estimate` flag. Seconds are spool-up plus the client's travel envelope; the cooldown is waited between consecutive hops; calibration is not included. `Tunnel` reads the global tunnel record (entrance 15 km, tunnel 110 km, exit 8 km), and a tunnel hop runs at the drive's tunnel speed limit. That is a floor, since the tunnel is flown and no duration is authored. Probe `examples/travel_routes.rs`. Umbrella feature `travel`, module `sc_holotable::travel`, prelude exports `Travel`, `Route`, `Hop`, `HopKind`, `Stop` and `Tunnel`.
- **`sc-travel`: `Travel::order` plans the fastest order for a set of stops.** A `Tour` is built with:
  - `Tour::new(start)` or `Tour::anywhere()` for an open start, where the first stop costs no travel;
  - `visit(place)` or `visit_any(&places)`, which add a stop and return its `StopId`; "any one of these" choices are solved together with the order;
  - per stop: `.dwell(s)`, `.overhead(s)` and `.after(id)`;
  - `require(before, after)`, usable whatever order the stops were added in, and `then(&[..])` for stages;
  - `overhead(s)`, the arrival cost paid once per place arrival (consecutive stops at one place pay it once, and it is at least the drive's cooldown);
  - `end_at(place)` / `end_at_start()` / `end_anywhere()`.

  `order(&tour, &drive, usable)` returns a `Plan` of `Visit`s (stop, chosen place, route, `at` = seconds from the start, overhead, dwell) plus the finish route. It minimises total time. Up to `EXACT_STOPS` (12) stops it is exact: Held–Karp over the visited set and the last choice, tested against brute force. Beyond that, a greedy start from every first stop is improved by local search with random kicks; it matched the exact result on every random 9-stop test. `None` when a stop is unreachable or the rules form a cycle. Probe `examples/tour_plan.rs`: on LIVE, a shopping run puts two parts at the Lorville shop they share.
- **`sc-items-ship-components`: `JumpDrive` sheet on `ShipComponentStats::jump`.** It carries `tunnel_forces`, `tunnel_speed_limit` (the forces record's `linearSpeedLimit`: 1200 m/s for S4 drives, 1000 for S1 to S3) and `fuel_usage_efficiency`.
- **`sc-vehicles`: `Quantum` gains `jump_drive` and `tunnel_speed`.** Both come from the loadout's jump drive.
- **`sc-holotable` prelude:** also exports `Bodies`, `Body`, `JumpLink`, `JumpLinks`, `Waypoint` and `Waypoints`.

## [v0.52.0] - 2026-11-16

### Added

- **`sc-law`: new foundational crate with `Jurisdictions`.** It covers every `Jurisdiction` record: name key, parent and `respects_parent_laws`, prison flag, stolen-goods limit, contraband (`prohibited_resources` as `ResourceType` GUIDs, `prohibited_goods` as entity-class GUIDs) and `controlled_substances` (resources, commodities and the possession limit per class). Built with `Jurisdictions::build(&RecordStore)` or `JurisdictionsBuilder`, readable through `RecordCollection`. References stay GUIDs: the probe `examples/jurisdictions.rs` asserts that every resource reference resolves in `Resources` and every goods reference is an `EntityClassDefinition`. Parent laws are passed through raw; whether a parent's lists apply in game is unverified, so there is no inherited-law helper. Umbrella feature `law`, module `sc_holotable::law`, prelude exports `Jurisdiction`, `Jurisdictions` and `ControlledSubstanceClass`.
- **`sc-extract`: `RecordPath::short_name()`.** Returns the record name without its `Type.` prefix (`Jurisdiction.ArcCorp` reads `ArcCorp`). Use it as a label, never as a join key.

### Changed

- **`sc-holotable`: `Foundations` and `HolotableSnapshot` gain `jurisdictions`; `HOLOTABLE_COOK_VERSION` 9.** The `foundations` feature now pulls `law`. v8 snapshots are rejected and rebuilt.

## [v0.51.0] - 2026-11-15

### Added

- **`sc-locations`: `Locations::system_of(place)`.** Gives the solar-system `StarMapObject` a place belongs to (`StantonSolarSystem`, `PyroSolarSystem`, `NyxSolarSystem`). These records have no parent and no children, so the hierarchy never reached them. The join runs through the `SSolarSystem` records: a place belongs to the system whose `DefaultLocation` shares its star. `sc-locations` now enables the `ssolarsystem` feature, and `LocationsBuilder` visits `SSolarSystem` records as well.

### Changed

- **`sc-mining`: `QualityRoll::locations_at` ends with the place's solar system.** Pyro's system-wide quality overrides (35 resources) now apply to Pyro rocks: average quality rises 4 to 13 points per resource, and Bexalite 43. The client builds a rock's location list from its universe hierarchy, the rock's node and every node above it, with each MegaMap system as a node over its containers. The system node is read from the client's location-debug builder, not from the runtime graph builder. The probe now asserts three splitting providers: the Keeger belt, and two that split by system (`HPP_Pyro_DeepSpaceAsteroids`, whose 40 Nyx QV extraction-station places reuse the template, and `HPP_Stanton2c_Belt`, reused at Pyro6).
- **`sc-holotable`: `HOLOTABLE_COOK_VERSION` 8.** `Locations` persists the system links, so v7 snapshots are rejected and rebuilt.

## [v0.50.0] - 2026-11-15

### Added

- **`sc-mining`: quality per place.** `QualityRoll::locations_at(&Locations, place)` gives the location ids for a rock at a `StarMapObject`: the place, then its parents. `QualityRoll::source(element)` names where the element's distribution comes from, as a `QualitySource`: the location whose override applies, or `Default`. Places with the same source for every element a rock holds get the same odds, so a provider's places can be grouped by source. In LIVE 4.10 one provider of the 17 that serve several places splits: the Keeger belt, whose 30 placed `Rockcracker` clusters override Savrilium and Torite. A gap stays open: the `PyroSolarSystem` override (35 resources) is on no place's parent chain, and whether the client counts it is not proven. Probe: `sc-mining/examples/mining_quality_places_probe.rs`.

## [v0.49.0] - 2026-11-15

### Added

- **`sc-mining`: exact quality odds.** `QualityRoll::odds(element, quality_scale)` returns a `QualityOdds`: each quality the roll can give with its probability (`steps`, `at_least`, `mean`). It takes the same steps as the roll (location override, the normal truncated at `min - 0.5` / `max + 0.5`, `qualityScale` truncation, quantization), but each `Q`'s probability comes from the client's normal CDF instead of a draw. `Composition::chance_at_quality(element, min_quality, &roll, runs)` is the chance a rock of the composition holds the element at that quality or better. Which parts a rock holds still comes from the composition roll over `runs` seeds; the quality odds are exact. A rock holding the element in two parts counts when either reaches the quality. Probe: `sc-mining/examples/mining_quality_probe.rs` checks the exact odds against 20 000 draws per part.
- **`sc-refining`: a new domain crate (umbrella feature `refining`).** `RefiningProcesses` holds the `RefiningProcess` records: speed × quality, with their names. `Refineries` holds the entity classes carrying `EntityComponentRefineryParams`. `RefineryPlacements::cook(&AssetSource, &Refineries)` finds where object containers place them and joins each to its star-map places (`places`, `has_refinery`). Refining yields are not in the data (the refining recipe types have no records), so none is modelled. Probe: `sc-refining/examples/refinery_probe.rs`, which also shows that no object container places a crafter (item fabricators and crafting benches are base-building items).

## [v0.48.0] - 2026-11-13

### Added

- **`sc-vehicles`: the power network answers what a pool takes, what is free, and what a player's pip does.** `PowerNetwork::pool_level(&Allocation, pool, mode)` is what a pool takes from the supply in whole segments (its target clamped to size and capacity; 0 when no member may run in the mode or none is on). `free_supply(&Allocation, mode)` is the plants' output less the drawing grants outside pools and every pool level. `set_pool_target` and `set_grant` (items outside a pool) follow the client's server-side handlers for a player's pips: clamp to `[0, size]` or `[0, request]`, decreases always pass, increases capped by free supply, no snapping to member minimums (a dynamic pool can hold segments its members cannot use, as in game). Read from client 4.10.3 (`irc_requestPoolTarget`, `irc_requestEntityTarget`). Probe: `sc-vehicles/examples/power_pool_sweep.rs`.

### Changed

- **`sc-vehicles`: `split_pools` writes the clamped target back** to `Allocation::pool_targets`, as the client does, so a target set above what a pool can take reads back as what it took.

### Removed

- **`sc-vehicles`: `Allocation::remaining`.** It went stale as soon as a target or grant changed; use `PowerNetwork::free_supply(&allocation, mode)`.

### Fixed

- **`sc-vehicles`: a fixed pool no longer grants a member more than it asks for.** When the members ask a fractional total below `poolSize` (the pool size rounds up), a full target gave each member `target / total` of its request, above 1. The client caps that share at the full request. On LIVE 4.10.3, 607 fixed pools across the vehicle records (AI and variant records included) ask such a total; the Argo MOLE's guns went from 1.667× their request to 1×.

## [v0.47.2] - 2026-11-13

### Fixed

- **`sc-vehicles`: a port's unknown sub-type no longer narrows what fits.** The Drake Marauder's power plant ports list `subtypes="$editable"` (a flag written into the sub-type list), so `fits`, `Loadout::check` and `Loadout::candidates` refused every power plant there, the stock LightBlossom included. A sub-type the bindings do not know (`EItemSubType::Unrecognized`: a flag, an item type such as `CargoGrid`, an empty entry) now matches only its own value and does not narrow the port's list. On LIVE 4.10.3 the Marauder's ports take the Arrow's 32 S1 power plants, and none of the 126 items the game's own loadouts put on such ports is refused on type (20 were). Probe: `sc-vehicles/examples/power_plant_ports_probe.rs`.
- **`sc-regen` waits for a launcher patch instead of failing.** A run that
  finds a launcher run open on an install now polls until it ends (up to two
  hours) and regenerates the patched build, so a patch started right after
  boot no longer raises a "sc-regen failed" toast and waits for the next
  three-hourly run. Installs the launcher left half-patched, a patch that
  outlasts the wait, and a game started meanwhile are logged skips, not
  failures.

## [v0.47.1] - 2026-11-12

### Bindings

- Regenerated from SC 4.10.3-live.13165946 (`datacore/4.10.3-live.13165946`), since `datacore/4.10.2-live.12913470`.

## [v0.47.0] - 2026-11-11

### Added

- **`sc-loot`: where loot sits — `LootPlacements`.** `LootPlacements::cook(&AssetSource, &Lootables)` walks every object container (live p4k) for the entities that place a lootable: by its class (`Placed::Entity`: corpses, a few placed NPCs) or by a `looseSubConfigBase` naming a harvestable slot config (`Placed::Container { entity }`: racks, crates, lockers). Each `LootPlacement` has its `socpak`, `count` and `places` (`StarMapObject`, realizations), and `at(&place)` gives the entities there. `LootPlacements::at(&place)` lists the lootables at a place; `compose` is the pure join.
  - On LIVE 4.10: 121 of 276 lootables are placed, and 378 of 529 container placements reach a place. A place is usually the planet or moon, not the outpost. Event and mission content (Siege of Orison, Fleet Week, hijacked ships) and the `loc/mod/ugf` layouts reach none.
  - Probe: `sc-loot/examples/placement_probe.rs`.
- **`sc-loot`: `LootTables::drops(&LootConfig)`**, what a config can yield under the client's rules; plus `LootTables::layers_admit` and `LootConfig::table_used`. The client fills from the v2 table when it has archetypes, else from the v3 one (client 4.10.197).
- **`sc-loot`: drop chances.** Two ways to get them:
  - `LootTables::shares(&LootConfig)`: each item's chance to be one pick, from the weights alone, times `chanceToGenerate`.
  - `LootTables::simulate(&LootConfig, capacity, volume, runs, seed)`: rolls whole fills as the client fills a container. It returns `Odds` with the share of fills that generate, the results per fill, and per item a `DropChance` (`chance` per fill, `expected` count).

  The fill rules were read from the client (4.10.197): v2 archetype minimums and maximums; v3 chance to exist, priorities, choice and dupe limits; stacks; spawn-withs; the fullness target, pruning level and fullness mode. `MAX_RESULTS` bounds a fill with no other bound. Probe: `sc-loot/examples/chance_probe.rs`.
- **`sc-loot`: `LootConfig` carries the rest of the loot constraints:** `fullness` (`fullnessFactorRange`), `pruning`, `fullness_mode`, and a slot's `SlotWeights` (`relativeProbability`, the config's total, `initialSlotsProbability`). A slot's `container` falls back to its `harvestable` preset's entity class. On LIVE 4.10 all 2,088 slot configs now name a container (1,321 before), and 2,077 of those have a known capacity.
- **`sc-items`: `Item::occupancy`**, the SCU an item takes in an inventory (`AttachDef.inventoryOccupancyVolume`). Every item that can drop as loot has one on LIVE 4.10.
- **`sc-locations`: `ObjectContainers::places_of(socpak)`**, the `StarMapObject`s a socpak's content belongs to, each with how many times the socpak is realized there. `sc-gathering` now uses it; its results are unchanged.

### Changed

- **`sc-loot`: a v3 table's picks must pass the lootable's secondary layers.** Read from the client's decision tree (4.10.197): a layer keeps only the items one of its entries matches, then picks among them by weight. The rarity layers have no catch-all entry, so they drop items. `Source::Loot` (`sc-acquisitions`) shrinks from 3,746 to 3,714 items on LIVE 4.10 and names only the table a config fills from. Probe: `sc-loot/examples/secondary_dig.rs`.
- **`sc-locations`: `ObjectContainers` also indexes entities that nest a socpak through `EntityComponentObjectContainer`, whatever their class.** Before, only classes named `*ObjectContainer*` counted, which cut outposts and caves off from their planet. On LIVE 4.10 this goes from 39,675 to 66,103 placements; `Universe` lookups are unchanged.

## [v0.46.0] - 2026-11-09

### Added

- **`sc-items-visuals`: `Garments`** lists what each worn item covers (`Garment`, `GarmentZone`, hidden ports), and `Garments::outfit` applies the game client's layer rule to a set of worn items. A zone that depends on a tag condition reports `ZoneState::Conditional`, since those conditions are not evaluated. Probe: `garments_probe`.
- **`sc-extract`: `Submesh::zone` and `zone_hash`.** A character mesh piece names the body zone it belongs to, which is the join between a mesh and `SCItemClothingParams` chunks. Probe: `clothing_zones`.

### Fixed

- **`sc-extract`: `AnimationClips` decodes rotation format `0x83`.** Five packs were refused whole for it, including both `weapons/reloads.dba`; every human clip now decodes.

## [v0.45.0] - 2026-11-09

### Added

- **`sc-extract`: `AnimationClips`** reads `.dba` and `.caf` files into per-bone rotation and position keys (`AnimationClip`, `BoneChannel`, `Keyframe`). An unknown key format is an error for the file rather than a guess. Probe: `animation_clips_probe` reproduces a published standing pose to the digit and decodes every human clip.
- **`sc-extract`: `Bone::controller_id`, `Bone::local_position` and `Bone::local_rotation`.** A channel joins a skeleton through `controller_id`.
- **`sc-extract`: `Pose`** evaluates clips on a skeleton: bind pose, base clips, additive layers, weights, and model-space transforms (`BoneTransform`). `AnimationClip::additive` comes from the file header; `BoneChannel::rotation_at` / `position_at` and `AnimationClip::last_frame` sample a clip. Probe: `pose_probe`.

## [v0.44.1] - 2026-11-09

### Fixed

- **`sc-extract`: `AssetSource::open_indexed` no longer maps the archive.** A mapping of a whole 159 GB `Data.p4k` holds 312 MB of commit before a page is touched; indexed sources now read by position. An index cooked with v0.44.0 stays valid.

## [v0.44.0] - 2026-11-09

### Added

- **`sc-extract`: `AssetIndex` and `AssetSource::open_indexed`** read a known set of files through cooked pointers, without loading the archive's file list (a second and hundreds of MB on a live build). `AssetIndexBuilder` lists files while the archive is open anyway; the archive's tail is checked on open and each file's own header on read, and a path the index does not list opens the whole archive once. `AssetSource::holds_file_list` says whether that happened. Probe: `asset_index_probe` compares reads through the index with a full open.
- **`sc-items-visuals`: `Visuals::add_files`** lists every file the recipes can draw from for such an index.

### Changed

- **`sc-extract`: reading a file by its DataCore path tries `Data\` first**, saving a scan of the file list per read.

## [v0.43.0] - 2026-11-09

### Added

- **`sc-extract`: `MeshGeometry::read_level` and `read_shape_level`** read one of the game's own detail levels (`_lod1` to `_lod5`, about half the triangles each), or the nearest finer level a file has. The new `MeshGeometry::level` field says which was read. Probe: `mesh_level_probe` checks that levels share the full mesh's nodes and bones on real ships, items and skins.

## [v0.42.1] - 2026-11-08

### Fixed

- **Windows builds of this workspace link with `rust-lld`, and debug builds carry no debug info for the generated bindings.** `cargo test --workspace` could fill 32 GB with parallel `link.exe` runs. Workspace build settings only; consumers are not affected.

## [v0.42.0] - 2026-11-08

### Added

- **`sc-extract`: `MeshGeometry::read_shape`** reads positions, normals, indices, submeshes, nodes and the material name, and leaves tangents, UVs, colours and bone weights empty, for drawing without textures. Probe: `mesh_shape_probe` asserts every kept field equals `read`'s on real files.

## [v0.41.0] - 2026-10-24

### Added

- **New crate `sc-loot`: loot tables and what carries them.**
  - `LootTables::build(&Datacore, &Items, &Tags)`: every loot table of both generations (161 v2 `LootTable`s, 59 `LootTableV3Record`s on LIVE 4.10, both still in use), normalised into one model: weighted `TableArchetype`s, `Archetype`s of weighted `LootEntry`s with a `Selector` (`Tags(TagTerm)` / `Entities` / `Other`) and the items it picks resolved, stack sizes, v3 spawn-withs and table options (chance to exist, choice / dupe limits, priority count). `LootTable::items()`, `LootTables::by_item(&guid)`, `selects(&TagTerm, &guid)`, `admits(&PoolFilter, &guid)`.
  - `Lootables::build(&Datacore, &LootTables)`: every record a table is attached to, by `LootableKind`: 140 entities (NPC actors and corpses with a `LootGenerationComponentParams`) and 136 harvestable configs (`SubHarvestableConfigRecord`, `SubHarvestableMultiConfigRecord`) with 2,088 slot configs, each a `LootConfig` (v2 / v3 table, resolved `PoolFilter`, chance to generate, results limit, secondary choices, container entity). `Lootables::by_table(&guid)`.
  - Read from the client (4.10.197): only entity classes tagged `LootGeneration.CanGenerateAsLoot` can be picked; a tag selector matches through the tag tree (each positive tag's subtree, intersected, the negative tags' subtracted); a v2 entry's term is its tag plus `additionalTags`, less the archetype's `excludedTags`; a v2 archetype's secondary groups (rarity bands) narrow its picks to items in one band of each. Inferred, not read: what pool filter `Cumulative` / `Additive` steps do, and how v3 secondary choice layers act (taken as weights).
  - Probes: `sc-loot/examples/loot_probe.rs`, `tag_match_dig.rs`.
- **`sc-acquisitions`: `Source::Loot { table }`**: an item a lootable's table can drop and that lootable's pool filter admits. On LIVE 4.10, 3,746 items drop as loot; every item only loot supplies is FPS gear, clothing, consumables or attachments.
- **`sc-holotable`: `loot` feature and module** (pulls `items`, `tags`; in `all-t1`); the prelude has `LootTable`, `LootTables`, `Lootable`, `Lootables`. The `acquisitions` feature pulls `loot`.

### Changed

- **`sc-acquisitions`: `Acquisitions::build` takes `&LootTables` and `&Lootables`** (sc-loot) after `&Missions`.

## [v0.40.0] - 2026-10-24

### Added

- **`sc-vehicles`: `ShipSignature`**, a ship's EM, IR and cross-section as its power screen shows them. `ShipSignature::compute(&Readout, &Vehicle, Option<&VehicleArmor>)` multiplies the readout's EM and IR, and the hull's manual cross-section per axis, by the armour's `signalElectromagnetic` / `signalInfrared` / `signalCrossSection`. `cs()` is the largest axis, the figure the header shows.
  - Client 4.10.197: the armour installs itself into the vehicle's signature system as a modifier on attach, and the header's CS is the largest axis. That the modifier multiplies the summed items is inferred, not read.
  - Valerie's F7C-M Super Hornet Mk II (armour 1.13) with thrusters at 4: items 16,057 EM / 5,338 IR become 18,144 / 6,032, against the screen's 18.1K / 6.0K; CS 8,040 × 1.13 = 9,085, against 9.0K. With thrusters off, EM still reads 0.1K under the screen.
  - Probe: `sc-vehicles/examples/signature_probe.rs`.

## [v0.39.1] - 2026-10-23

### Fixed

- **`sc-vehicles`: a fixed power pool is no longer capped by a running sum of its members' requests.** `PowerNetwork::split_pools` capped every pool's target by the members' requests summed and truncated after each member. In the client that running sum is the capacity of a *dynamic* pool only (`FUN_1428469a0`); a fixed pool is capped by its `poolSize` and its active members' total (client 4.10.197).
  - Guns that each ask under one segment hit it: Valerie's F7C-M Super Hornet Mk II (Ardor-3 SA ×2 and Attrition-3 ×2 at 0.75, M6A ×2 at 1.6, 6.2 together) stopped at 2 weapon pips; the game allows 4, and so does `split_pools` now.
  - Dynamic pools keep the running capacity, both as a cap and as what a full share is measured against.
  - Probe: `sc-vehicles/examples/pool_dig.rs`.

## [v0.39.0] - 2026-10-23

### Added

- **`sc-missions`: `MissionRewards::weighted_items`**: each `ContractResult_ItemsWeighting` as a `WeightedItems`, whose `ItemGroup`s (`weight`, the `ItemAwardWeightingsRecord` it comes from or `None` when inline, `items`) are one-of-by-weight. Tag-searched awards (`ItemAwardTag`) are never used in the data and are skipped.
- **`sc-acquisitions`: `Source::Reward(Grant)`**: an item a reward hands out. `Grant::Missions(ids)` lists the missions whose item rewards (scrip included) or weighted item groups (weight above 0) hold it; `Grant::Generator(entity)` is a reward terminal whose `SRewardGeneratorComponentParams.rewardPool` holds it.
  - On LIVE 4.10 that covers every record a reward struct anywhere in the DCB hands out, except 15 in two `ItemAwardWeightingsRecord`s no record references (`IAWR_hangerFlairs`, `IAWR_HighTierShips`). The probe walks every reward struct on the raw layer and asserts this.
  - Event ladders grant badges, and `AwardService_Award` holds no item, so items an event grants for badges (the Iasi event's Helios IP-20) stay `Unknown`.

### Changed

- **`sc-acquisitions`: `Acquisitions::build(&Datacore, &Vehicles, &PortContainers, &Blueprints, &Missions)`**: it takes the `Datacore` (reward terminals) and reads the crafting whitelist from it, so the `&GlobalParams` argument is gone.

### Removed

- **`sc-missions`: `OtherReward::ItemsWeighting`**: the reward is modelled as `MissionRewards::weighted_items`.

## [v0.38.0] - 2026-10-23

### Added

- **`sc-acquisitions`: `Source::Craft { blueprint, unlock }`**: an item a blueprint makes that a character can unlock. `Unlock::Default` means every character starts with it (`CraftingGlobalParams`' whitelist; the P4-AR and P4-AR magazine, the S-38 pistol and its magazine, and four light armor pieces). `Unlock::Missions(ids)` means the missions whose blueprint reward (chance above 0) has a pool holding it. The data does not say which missions the servers run, so this counts every one.
  - On LIVE 4.10, crafting adds 538 records that nothing else supplies; the M4A, a locked-only gun in phase 1, is made by a blueprint 6 missions grant.
  - 923 of the 1,618 item-making blueprints neither start unlocked nor sit in a mission reward pool. Any other way to get them is not read, so their items stay `Unknown`.

### Changed

- **`sc-acquisitions`: `Acquisitions::build` takes `&Blueprints`, `&GlobalParams` (sc-crafting) and `&Missions` (sc-missions)** after `&Vehicles, &PortContainers`. The umbrella's `acquisitions` feature now pulls `crafting` and `missions`.

## [v0.37.0] - 2026-10-23

### Added

- **New crate `sc-acquisitions`: `Acquisitions::build(&Vehicles, &PortContainers)`**: how a player comes by an item or a vehicle, as far as the client data shows. One `Acquisition` per vehicle and per item some vehicle's stock carries:
  - `sources`: why it is obtainable. So far `Source::Listed(Listing)` (a player vehicle itself) and `Source::Stock { vehicle }` (carried by a player vehicle's stock loadout, at any depth).
  - `mounts`: every place any vehicle's stock carries it, with port path and whether the port is editable; `locked_only()` when every mount is locked.
  - `listing` for a vehicle.
  - `status()` / `Acquisitions::status(&guid)`: `Obtainable` (any source), `Unobtainable` (an AI, mission or display variant), `Unknown` (no source; also any record the collection does not hold). Shop stock is server-side, so no part reads unobtainable.
  - Locked-only mounts are a hint, not proof: the M4A (`BEHR_LaserCannon_S2`), which shops sell, sits only in locked sentry turret ports, just like the Bengal turret's Slayer cannon.
  - On LIVE 4.10: 221 base, 25 edition and 52 reward vehicles are obtainable, 849 variants unobtainable. Probe: `sc-acquisitions/examples/acquisitions_probe.rs`.
  - Crafting, rewards, loot and NPC spawns follow as further sources; each will add arguments to `build`.
- **`sc-holotable`: `acquisitions` feature and module** (pulls `vehicles`; in `all-t1`); the prelude has `Acquisition`, `Acquisitions` and `AcquisitionStatus`.

## [v0.36.0] - 2026-10-23

### Added

- **`sc-vehicles`: `quantum_trip(travel, distance)` → `QuantumTrip { travel, peak, cooldown }`**: a jump's travel time, its peak speed and the cooldown after it (client 4.10.197). `Quantum` gains `trip(d)`, `spline_trip(d)` (with `splineJumpParams`) and `cooldown(d)`.
  - The cooldown scales with the peak speed: `cooldownTime` × clamp(peak / `driveSpeed`, 0, 1). A jump that reaches full speed gets the full `cooldownTime` (spviewer's "Max Cooldown"), a short hop less. The Khaos (13.5 s) cools for 3.96 s after 1 GM, 9.38 s after 5 GM and 13.5 s from 9.25 GM.
  - `quantum_time` is unchanged and now returns `quantum_trip(..).travel`.
- **`sc-weapons`: `Missile::cluster`**: a cluster missile's `Cluster` (release timing from `clusterParams` and its `Submunition`s, each with port, GUID and explosion damage), plus `Missile::total_damage()`, the body and every submunition together.
  - The submunitions are the missile items in the missile's own default loadout, named by class name.
  - On LIVE 4.10 the Rattler II carries 7 Venom rockets: 1,370 + 7 × 300 = 3,470, as spviewer shows. The Viper also has cluster params but is a `GroundVehicleMissile`, so not in `missiles`.
  - Probe: `sc-weapons/examples/cluster_probe.rs`.

## [v0.35.0] - 2026-10-22

### Added

- **`sc-items-ship-components`: `ShipComponentStats::distortion`**: the `SDistortionParams` sheet as a `Distortion`: `maximum` (the pool), `decay_delay` (s), `decay_rate` (points/s), `warning_ratio`, `recovery_ratio`, `power_ratio_at_max` and `power_change_only_at_max`.
  - On LIVE 4.10 coolers, power plants, quantum drives, shields, radars, life support and jump drives carry it. The other component kinds do not.
  - Outside radars and jump drives, a full pool decays in 15 s after a delay of 1.5 s × size (S0 as S1). The JS-400 holds 8,500 and the TurboDrive 6,500, as starcitizen.tools shows for 4.10.2.

## [v0.34.0] - 2026-10-21

### Added

- **`sc-locations`: `Waypoints::build(&Universe)`**: every positioned star-map object with quantum travel data. Each `Waypoint` has its GUID, name key, `LocationKind`, system (the star the star map roots it at), system-global position and `QuantumTravel` radii.
  - `distance(a, b)`: centre to centre, `None` across systems.
  - `travel(a, b)`: less the destination's arrival radius.
  - `in_system(&star)`.
  - On LIVE 4.10, Hurston–Crusader is 31.924 Gm, and Ariel sits its `OrbitalRadius` from Hurston to within 4 m.
  - The kinds are the star map's own: Lagrange points are `Asteroid`, and the Pyro and Nyx gateways are `Anomaly`.
- **`sc-locations`: `ObjectContainers::systems(assets, depth)`**: the `*system.socpak` files and `depth` levels below them. Depth 1, the bodies plus their stations and outposts, reads in about 1 s instead of a full cook.
- **`sc-locations`: `Location::quantum`**: `StarMapObject.quantumTravelData`'s arrival, obstruction and adoption radii. Hurston arrives at 1,050,000 m. `HOLOTABLE_COOK_VERSION` is now 7.

## [v0.33.0] - 2026-10-21

### Added

- **`sc-items-ship-components`: `Afterburner::at(level)`**: boost at capacitor assignment level 0–6 (client 4.10.197). It returns a `Boost`:
  - `regen_s`: empty to full, including the regen delay.
  - `deplete_s`: full to empty at rest.
  - `angular_velocity_multiplier`: the boosted pitch / roll / yaw multipliers.
  - The Constellation Mk5 refills in 26.7 s (+1.1) at 6/6 and drains in 20 s, as spviewer shows.
  - `Afterburner` gains the curves the client reads (`regen_curve`, `nav_regen_curve`, `usage_curve`, `angular_scaling`) as a `Curve` (`BezierCurve`, keys of in-handle / point / out-handle).
  - `DEFAULT_CAPACITOR_LEVEL` = 2, the client's 1/1/1 split, which is in client code, not the data.
- **`sc-missions`: reputation joins for the gRPC `ReputationService`.**
  - Org `geid` → `FactionReputations::by_geid(u64)` / `guid_by_geid`, plus a new `FactionRep::geid` field.
  - `standings_id` → `ReputationScopes` (on `Missions::rep_scopes`). Each `ReputationScope` has its record and scope names, display key, ceiling, initial value and `ranks` (standing GUIDs sorted by `minReputation`, lowest first).
  - `Standing` gains `drift_reputation` and `drift_time_hours`.

### Changed

- **`sc-missions`: `FactionReputations` and `ReputationStandings` implement `RecordCollection`.** Their inherent `get` / `len` / `is_empty` are gone, so bring the trait into scope (it is re-exported from `sc_missions`).

### Fixed

- **`sc-missions`: `FactionRep::record_name` is the record's name.** It read the `name` field, which is `(Default)` on all 39 factions in LIVE 4.10.

## [v0.32.0] - 2026-10-21

### Added

- **`sc-vehicles`: `Crew::compute(vehicle, loadout, vehicles, items, containers)`**: a vehicle's seats (`Station`s) and what each one does (`Role`: `Pilot`, `Copilot`, `MannedTurret`, `RemoteTurret { turrets }`, `Mining`, `Salvage`). `Crew::size()` counts the seats that have a role; a seat without one is a passenger.
  - Read from the control priorities on each seat's port, not from names. Of the seats claiming an item, the highest priority controls it. Controllers pass control on: the Mk5's gunner seat claims the weapon controller tagged `gunnerSeatLeft`, which claims the lower turret.
  - The pilot holds the highest claim on the flight controller. A copilot claims it below the pilot.
  - On LIVE 4.10 the crew count matches the crew size in the ship record for 196 of 246 listed vehicles.
  - Docked vehicles are left out unless the host has no pilot: the Caterpillar's command module seats are listed below its docking port.
- **`sc-extract`: controller definitions on vehicle ports.** `VehiclePort` gains `controllable_tags`, `user_control` and `usable_control` (`PriorityGroup`s with a `ControlPriority`).
  - `sc-vehicles`: `Port` carries the same three fields, from the vehicle XML's `ControllerDef` and from the entity's `SItemPortDef.control` (the Paladin's ports are defined there).
- **`sc-extract`: `VehiclePart::destroys_vehicle`**: losing the part destroys the vehicle. Set when its damage behaviours fire a damage group that contains `Destroy`. Examples: the Mk5's `geo_body`; the Freelancer's nose, body and tail.
- **`sc-items-ship-components`: `MissileController`**: max armed missiles, launch cooldown and lock angles (`SCItemMissileControllerParams`), on `ShipComponentStats::missiles`. The common `Controller_Missile` arms 4 and waits 4 s between launches. There is a new `ShipComponentKind::MissileController`.

### Fixed

- **`sc-vehicles`: a port defined twice is mounted once.** On 14 ships, `Vehicles::build` listed a port twice, so the stock tree held its item twice, counting its power draw and storage twice. Some were defined in both the hull XML and the entity (the Caterpillar's docking module), others twice in one source (the 100i's life support). The first definition is kept, the one `Vehicle::port` already read.

## [v0.31.0] - 2026-10-21

### Added

- **`sc-items-ship-components`: `Radar::aim_assist(ratio)`**: the aim-assist distance at the radar's functionality ratio. It's `min + (max − min) × ratio`, continuous, with no aim assist at 0 (client LIVE 4.10.197, `FUN_1433e2750` on `SSCEvtNotify_FunctionalityRatioChanged`).
  - The functionality ratio is supplied over requested for each resource the radar consumes, multiplied together. With its coolant met, that's the power ratio, so it moves one pip at a time: the Lephari at 6 of 8 reaches 2,707.5 m.
  - `aim_assist_buffer` is hysteresis, not part of the distance.

## [v0.30.0] - 2026-10-21

### Added

- **`sc-vehicles`: `Storage::compute`**: what a vehicle stores, from a loadout plus the entities its interior places.
  - Cargo grids (open containers) with their SCU, dimensions, and an `external` flag for the Hull C's struts.
  - Storage lockers (closed containers: personal storage, seat and bed storage) with their capacity.
  - Suit lockers and weapon racks with their slots. Each `Slot` lists what it `accepts`: the item types and sub-types of real items that match its port's types and size range. Weapon racks show `WeaponPersonal` `Small` (sidearm), `Medium` (primary) and `Large` (heavy) slots; `Rack::takes` and `Slot::takes` ask for one.
  - Docked vehicles are left out, as they are from the power network. `Place` says where each thing sits: a loadout port path, or an interior entity with its frame.
  - Probe `storage_probe` reproduces erkul's cargo SCU for the Constellation Mk V Centaurus (240), Freelancer (66) and Cutlass Black (46). It finds the Hammerhead's 40 SCU grid behind its cargo door's XML loadout, the Centaurus's 5 suit lockers and the Corsair's 8. All 246 listed vehicles read in about 17 s. The other totals match the published figures: Taurus 174, Andromeda 96, Freelancer MAX 120, Carrack 456, Starlifter C2 696, Caterpillar 576, Reclaimer 420, Polaris 576, Hull C 4,608.
- **`sc-items`: `Item::inventory`** (`Inventory`, `InventoryKind`): the `InventoryContainer` an item's `SCItemInventoryContainerComponentParams` names. It covers open (grid, `external`), open-always and closed containers, with dimensions and a closed container's capacity. `Inventory::scu` counts whole 1.25 m cells for a grid and returns the capacity for a closed container.
- **`sc-vehicles`: `Vehicle::inventory`**: the ship's own inventory (`VehicleComponentParams.inventoryContainerParams`, 1.5 SCU on the Centaurus, 432 on the Polaris).
- **`sc-vehicles`: `Interior::entities`** (`PlacedEntity`): the entities an interior's containers place, each with its class (`EntityClassGUID`), instance name and frame in the ship.

### Changed

- **`sc-vehicles`: `PortContainers::build(&Datacore, &AssetSource)`** now reads XML loadout files (`SItemPortLoadoutXMLParams.loadoutPath`), which 1,060 LIVE 4.10 entities use (doors, beds, lockers). The Hammerhead's main cargo grid hangs off its cargo-bay door that way, so stock trees, the power network and mass all see items they missed before. Entries name their class by record name, matched as manual entries' `entityClassName` is.
- **`sc-holotable`: `HOLOTABLE_COOK_VERSION` 5 → 6**, because `Item` gained `inventory`.

## [v0.29.0] - 2026-10-21

### Added

- **`sc-items`: `ItemClass` and `Item::class(&LocaleMap)`**: an item's class from the `Class:` line of its description, the only place the game keeps it (LIVE 4.10; no DCB field).
  - Ship components carry `Military` / `Civilian` / `Industrial` / `Stealth` / `Competition`.
  - On personal weapons and tools the same line names the weapon class (`Ballistic`, `Energy (Laser)`); those come back as `Other(text)`.
  - The parser splits on the literal `\n` `global.ini` uses and treats non-breaking spaces as spaces, so it reads `Class:\u{a0}Competition`, which the copies in Starlume and sc-langpatch missed.
  - Probe `item_class_probe`: 336 components classed, all in the five classes. 14 named components have no `Class:` line in the game's data (the Mauler set, Holdstrong, Frontline, Exotherm, "Main Powerplant").

### Fixed

- **`sc-vehicles`: a port that lists no types is locked.** `is_editable` now also requires a type, so `Loadout::candidates` offers nothing and `Loadout::check` refuses such ports as locked.
  - Before, the Centaurus's `hardpoint_life_support` (no types, flagged `editable`) offered every item in the game.
  - On the listed vehicles, such ports hold fixed systems: life support, relays, fuel controllers, the Skylark's lockers. erkul shows them locked, and the game doesn't let the player swap them.

## [v0.28.0] - 2026-10-21

### Added

- **`sc-vehicles`: `PowerNetwork::set_on(path, on)`** switches a plant or consumer on or off and sorts its pool again: switched-on members first. Grants stay as they are; call `power_on` or `split_pools` for the new allocation.
- **`sc-vehicles`: `port_frames(assets, vehicle)`**: each `hardpoint_*` helper's full frame in the ship's frame, position and orientation, from one `.cga` read. `port_axes` is now built on it.
- **`sc-vehicles`: the ship header on `Vehicle`.** New fields: `manufacturer` (the `SCItemManufacturer` GUID), `career_key`, `role_key` and `description_key` (from `VehicleComponentParams`). All are `#[serde(default)]`. `vehicles_probe`: all 246 listed vehicles have all four.
- **`sc-weapons`: serde on `ShipWeapon`** and the types inside it (`FireActionKind`, `ChargeModifier`, `DamageSummary`, `SustainKind`, `HeatModel`, `EnergyModel`), plus `WeaponPower` and `LoadoutContext`. A consumer can cook its guns and compute `powered` / `burst_dps` / `sustained_dps` / `effective_dps` without the Datacore. `weapons_probe` now runs the erkul Centaurus figures on guns read back from a `ProcessedSnapshot`.

### Changed

- **`sc-weapons`: `ShipWeapon::entity_handle` is `Option<Handle<_>>`.** It is `Some` when built from a parse. It is not serialized, because a handle indexes the pools of the parse that built it, so a deserialized weapon has `None`; re-resolve it by `guid`.
- **`sc-vehicles`: pool members with equal sort keys keep loadout order**, so switching an item off and on again restores the order `build` gave. The client's own tie order has not been read.

## [v0.27.2] - 2026-10-21

### Fixed

- **`sc-holotable`: `HOLOTABLE_COOK_VERSION` 4 → 5.** v0.27.0 added `tags`, `required_tags` and `mass` to `sc_items::Item` without bumping it. Because the fields are `#[serde(default)]`, a `HolotableSnapshot` cooked before v0.27.0 loaded without error but with those fields empty until the next game patch forced a re-cook. Snapshots saved with version 4 are now rejected on load, so consumers rebuild once.

## [v0.27.1] - 2026-10-21

### Performance

- **`sc-mining`: `simulate_timeline` no longer allocates per tick.** The drained-hit and energy buffers are reused, and the cache of rocks with only some lasers' modifiers on is keyed by a bitmask instead of a copied `Vec<bool>`. `hit_consistency` skips `powf` once the history window is full, and lasers that have fired without a break share one `c` per tick. Output is bit-identical (54 recorded runs with beam cuts, module activations, three tick/hit timings and six seeds hash the same before and after), so cached results stay valid.

## [v0.27.0] - 2026-10-19

### Added

- **`sc-extract`: vehicle XML reader** (`VehicleDefinition`), the first piece of the ship model for Starlume's loadout calculator.
  - `VehicleDefinition::read(assets, path, modification)` reads a ship's hull XML, named by `VehicleComponentParams.vehicleDefinition`. It applies the record's modification: first the `patchFile`, whose top-level elements replace the base elements with the same `id`, then the `<Elem idRef name value>` patches.
  - It gives the `Part` tree: name, class, parent, mass, `damageMax`, detach ratio / probability.
  - Each `ItemPort` gives size range, flags, port and required tags, display name, weapon group, typed `EItemType` / `EItemSubType` types, and pitch / yaw limits.
  - Also the ship's `itemPortTags` / `requiredItemTags` and the vehicle damage multipliers.
  - `hull_health()` sums `damageMax`; `hull_mass()` is the root part's mass.
  - A patch file missing from the archive (three LIVE 4.10 wreck records) logs a warning and keeps the base.
  - Probe `vehicle_xml_probe`: the RSI Constellation Mk V Centaurus reproduces spviewer / erkul (170,500 hull HP over 31 parts, 45,000 vital body, 1 / 12 / 14 / 4 part split, 1,240,000 kg). All 1,147 vehicle records read.
- **`sc-extract`: `Error::VehicleXml`**.
- **`sc-vehicles` (new domain crate; umbrella feature `vehicles`)**: ships and ground vehicles as a loadout sees them.
  - `Vehicles::build(datacore, items, containers, assets)` gives every entity with `VehicleComponentParams` (1,147 in LIVE 4.10):
    - its hull parts with HP and mass (`hull_health()`, `hull_mass()`), crew size and bounding box;
    - its ports: the hull XML's hardpoints plus the entity's own;
    - its `stock` loadout as a tree of `Mounted { port, item, children }`.
  - Stock loadout rule: an entry's item, or else the port's `defaultItem`; below it the entry's nested loadout, or else the item's own default loadout. Docked vehicles bring their hull's ports.
  - `Vehicle::insurance` gives the insurance claim terms: wait minutes and expediting fee (Centaurus 13.5 min, 6,750 aUEC).
  - `Vehicle::cross_section` gives the radar cross-section per axis (Centaurus 8,350 / 11,320 / 25,430; erkul shows the largest).
  - `PortContainers::build(datacore)` holds every entity's own ports and default loadout.
  - `fits(port, item, offered_tags)` checks the type / sub-type, size and tag rule. On the player-editable stock attachments of non-AI vehicles it rejects 1.5 %; locked ports are filled by force.
  - `Vehicle::offered_tags` collects the tags offered from above.
  - `has_flag` / `is_editable` follow the client's flag inheritance: `uneditable` locks a subtree, `$uneditable` only its port.
  - Probe `vehicles_probe`: the Constellation Mk V Centaurus resolves to every component spviewer lists, with its gimbals locked and their guns swappable.
- **`sc-vehicles`: resource network inputs** for the power and cooling model.
  - `ResourceProfiles::build(datacore)` holds every entity's `ItemResourceComponentParams` as `ResourceProfile`:
    - states with their generation / consumption / conversion / storage deltas (`ResourceUnits` as authored), minimum fractions and dynamic-amount overrides;
    - EM / IR signatures, power ranges and the power-plant modifier override.
  - `NetworkParams::build(datacore)` holds `ItemResourceNetworkGlobal`: per-size plant modifiers and the power-on distribution defaults.
  - `PortContainer::power_pools` lists the vehicle's `FixedPowerPool` / `DynamicPowerPool`s.
  - `network_items(loadout, vehicles)` lists the items on a vehicle's own network; a docked vehicle runs its own.
  - `plant_output` gives the client's share of several online plants. `signature_ratio` / `em_signature` give the power ratio with its range modifier and the EM it settles at.
  - `NetworkParams::mode_exclusions` / `excluded` give the master modes each item type is off in (quantum drives in SCM, shields in Navigation). `ResourceProfile` gains the item's own override and `on_by_default`.
  - Probe `ship_systems_probe`: the stock Centaurus gets 24 power from two Sedulity plants, as spviewer shows, and its nominal EMs and pools match.
- **`sc-vehicles`: `PowerNetwork`**, a loadout's power network as the client runs it (LIVE 4.10.197):
  - plants, consumers (request and minimum in micro-units, master-mode exclusions) and pools (members sorted as the client sorts them);
  - `supply`, `pool_size`, `pool_minimum`;
  - `power_on(mode)` gives the client's power-on distribution:
    - minimums, pool minimums, coolers, pool shares of half for weapons / engines / shields, then a top-up;
    - the client walks a runtime hash map, so the last segments can land on a different item than in game;
  - `split_pools` shares a pool target out to its members, so a player-set target can be applied;
  - `ratios` gives each item's power ratio.
  - `readout(allocation, mode)` gives what the engineering screen shows once temperatures settle (`Readout`, `ItemReadout`, from the client's `Signals`):
    - each item's power ratio with its range modifier, and its EM;
    - coolant made by the coolers, and coolant asked for by everything that heats (`P × ratio`);
    - cooler IR, which follows what is drawn from each cooler;
    - shield resource made by the generators, which is what the shield regenerates from;
    - `Readout::cooling()` gives the cooling bar.
  - `Signature::curve` holds the functionality curve; LIVE 4.10 has none.
  - `PortContainer::max_default_distribution`.
  - The probe reproduces the stock Centaurus at power-on in SCM and Navigation: coolers 4 + 4, flight controller 3 of 6, shields 2 + 2 (off in Navigation), guns 2 of 12.2, quantum drive off in SCM.
  - At power-on in SCM the probe's cooling bar is 33.65 / 82 = 41 %. spviewer's 65.9 % uses its own static formula.
- **`sc-items-ship-components`: per-kind sheets**, read through the typed surface:
  - `shield` (`ShieldGenerator`: HP, regen, delays, reserve pool, per-type resistance / absorption ranges);
  - `emitter` (`ShieldEmitter`: face layout, reallocation);
  - `armor` (`VehicleArmor`: damage multiplier, deflection, penetration, signal multipliers);
  - `quantum` (`QuantumDrive`: travel and spline-jump parameters, fuel, ranges);
  - `thruster` (`Thruster`: thrust, type, fuel burn);
  - `health` (`ComponentHealth`: HP and per-type damage multipliers);
  - `capacity` (`ResourceContainer.capacity` of fuel and quantum fuel tanks).
  - Probe `component_sheets_probe` re-proves them on the Centaurus's components.
- **`sc-vehicles`: `Loadout`**, an editable loadout:
  - `stock`, `at(path)`;
  - `chain(path)` gives the ports along a path and the items holding them;
  - `check(path, item)` returns `Refusal::Locked`, `NoPort` or `Misfit` when the item can't go in;
  - `candidates(path)` lists every item that fits;
  - `equip(path, item)` puts the item in with its own default loadout, dropping what the old one carried.
  - Probe `loadout_probe`: the Centaurus's gimbals are locked while their guns take the 11 S5 weapons. Two QuadraCell MT plants give 26, as erkul shows.
- **`sc-vehicles`: `Defense`** sums up a loadout's protection:
  - hull HP;
  - the armour sheet and its own HP;
  - the shield generators combined as the client combines them (`Shield::combine`: HP and regen add, delays averaged, resistance and absorption weighted by HP);
  - the emitter's face layout.
  - `flight_probe` re-proves it on the Centaurus: hull 170,500, armour 25,740 HP at 0.7 / 0.5, 2 × 5CA = 200,000 HP and 38,000/s, quadrant faces.
- **`sc-weapons`: `ShipWeapon::powered(&WeaponPower)`** gives an energy weapon as it runs at its power ratio, under the ship's `SRegenConsumerModifier` (client `FUN_145ce27e0`):
  - capacitor shots = round(load × `maxAmmoLoad` × multiplier);
  - regen = load × `maxRegenPerSec` × multiplier;
  - fire rate and damage per shot are unchanged.
- **`sc-vehicles`: `ItemportModifiers` and `weapon_power(…)`**: the attach-active item-port modifiers that change a vehicle's guns, and each gun's `WeaponPower` (its power ratio plus those multipliers).
  - Probe `weapons_probe`, the Centaurus at erkul's default (weapon pool 4 of 12.2, the engineering buff's ×9): CF-557 221 shots, 4.918/s, sustained 341.7; CF-337 152.3. erkul shows the same figures.
- **`sc-vehicles`: `Listing`** (Base / Edition / Reward / Variant) on every `Vehicle`, and `Vehicles::listed()` (bases and editions). No field marks a player ship, so it combines signals:
  - reward structs mark rewards;
  - the scenario and display flags mark variants;
  - insurance names the bases;
  - editions have their own name, no AI crew, are EA-ready and are not AI templates.
  - LIVE 4.10 lists 246 records with 240 names: all 222 of erkul's (GUID-joined) plus 24 event and special editions the data cannot tell apart. 27 are ground vehicles, 11 gravlev; there are 52 reward ships.
  - Also new: `Vehicle::insured_as`, `ai_crew`, `ea_ready`, `reward`, `scenario`, `display`, `explodes_from_hull_damage`, `ground`, `gravlev`.
- **`sc-vehicles`: projectile hits** (`Target::hit`) follow the client's `CVehicle::OnHit` (LIVE 4.10.197):
  - shield face: `D(1−R)A` taken, `D(1−R)(1−A)` passed on;
  - armour deflection, damage multiplier and wear;
  - the hull part a ray cast reaches (`Raycaster`, a BVH over the hull's collision shell) takes × (1 − 0.75 h);
  - the penetration cylinder reaches components with health (`ComponentHealths`), with per-type depth falloff, the fuse / component multipliers (`Vehicle::penetration`) and item resistances;
  - `Target::exposure` sweeps attack directions per component.
  - Probe `hits_probe` reproduces the hand-worked Centaurus cases: CF-557 taken by the shield, BEHR 15.19 / 18.56, both deflected by intact armour, ESPR S5 armour 665 / wear 538.65 / hull 176.69 / depth 0.036 m. With the armour gone, its 1.7 m reaches the radar (1.39 m deep) but no power plant (1.73 m at best).
- **`sc-weapons`: `ShipWeapon::penetration_radius_m`** (near / far radius). **`sc-items-ship-components`: `component_health()`**.
- **`sc-vehicles`: `Interior`**, the static geometry (walls, floors, ceilings, fixtures) a vehicle's object containers place, in the ship frame; `Vehicle::object_containers` lists them (`VehicleComponentParams.objectContainers`, offsets in the ship frame). Probe `interior_probe`: the Centaurus's two interior containers place 455 brushes from 155 files, all inside the hull. Entities the containers spawn and nested containers are not read yet.
- **`sc-extract`: `MeshGeometry::read` reads a helpers-only geometry file** (no companion streams, no `IvoSkin2`: seat-access points, button dummies) as its nodes without vertices instead of failing; `MeshGeometry` is `Default`.
- **`sc-extract`: `IncludedObjects`** (`object_container::included_objects`) reads the static geometry a `.soc` places; **`AssetSource::read_data`** reads a file by the path DataCore records write.
- **`sc-vehicles`: `scene()`** assembles a loadout for drawing as an `sc_items_visuals::Scene`: the hull and every installed item on its port's helper; vehicle ports without a helper (hull-XML hardpoints, entity ports like the Mk V's `hardpoint_tail`) sit on the hull node of the same name. Probe `ship_scene_probe`: the stock Centaurus draws 139 items on 65 hull hardpoints. `HullGeometry::node_parts` maps each hull mesh node to its damage part.
- **`sc-items-visuals`: `Attachment::port`**: the parent's port an attached item sits in, so a scene joins loadout data by port path.
- **`sc-items-visuals`: `Visuals` covers vehicle entities** as well as items, and **`Visuals::mounted_scene`** assembles an entity with what is installed on it (no stored-prop variants), taking attach points the record lacks from the caller.
- **`sc-extract`: `PhysicsProxies`** reads a geometry file's collision shapes (`STATOBJ_PHYSICS`, slots 0–3): boxes and closed trimeshes per node, with the slot's `ProxyKind` (`hits_rays`). Probe `physics_proxies_probe`: the Constellation Mk V hull has 36 (22 meshes, 14 boxes), each closed and enclosing its stated volume.
- **`sc-vehicles`: `HullGeometry`**: a loadout in 3D, in the ship frame.
  - The hull's render mesh (`parts`, to draw) and its closed collision shell (`collision`, what shots hit: the ray-colliding physics proxies) grouped by damage part. Each mesh node is named after its vehicle-XML `Part`.
  - Each mounted item's `Placement` on its port's helper node (hull, then the holding item's mesh), with its mesh bounds.
  - `GeometryPaths` gives every entity's geometry path.
  - The Centaurus has 31 parts, 1.16 M triangles and 192 placements.
- **`sc-vehicles`: `Armament`** lists a loadout's guns, missiles and countermeasure launchers with their port paths, for joining to their stats. The Centaurus has 12 guns, 32 StrikeForce II and 2 launchers.
- **`sc-items-ship-components`: `radar` and `ammo` sheets, and `ShipComponentKind::CountermeasureLauncher`.**
  - `Radar`: detection per signature type (sensitivity, piercing, passive / active), aim-assist distances, ping cooldown.
  - `Ammo`: `SAmmoContainerComponentParams` (initial / max / restock, the `AmmoParams` fired). The Centaurus launchers hold noise 5 and decoy 48.
- **`sc-vehicles`: `Quantum`**, a loadout's quantum drive and quantum fuel:
  - `time(distance)` follows the client's travel envelope (`quantum_time`): five mirrored, jerk-limited phases, solving for the peak on short trips. Times are truncated to 1e-7 s ticks; spool and calibration are not included.
  - `fuel(distance)` uses the drive's travelling-state QuantumFuel per Mm; `range()` divides the tank by it.
  - The Centaurus's Khaos: 0.022 SCU per GM, range 390.9 GM, as spviewer shows. 31.92 GM takes 170.6 s; spviewer shows 2:46 from an older model, rounded up.
- **`sc-vehicles`: `Flight::hydrogen_burn` / `hydrogen_capacity`** give the full-thrust burn per thruster type and the tanks. The Centaurus mains burn 0.5925 SCU/min from 46.8 SCU; nothing burns at rest.
- **`sc-vehicles`: `Flight`**, a loadout's flight figures under the legacy IFCS the PU runs:
  - speeds and angular velocity (boosted × the afterburner multipliers);
  - mass: hull, everything mounted and docked vehicles;
  - accelerations per direction in G, base and boosted. Each thruster counts once, along the axis it is most aligned with.
  - `port_axes(assets, vehicle)` reads each port's push axis from the hull geometry's helper nodes. `Vehicle::geometry` gives the hull geometry path.
  - Probe `flight_probe`: the Centaurus reproduces spviewer: 1.63 Mkg; forward 4.94, back 1.98, strafe 2.48, up 2.01, down 1.98 G; boosted 7.41 / 2.38 / 3.34 / 2.61 / 2.38; SCM 170, boost 365, NAV 1075; 22 / 35 / 18 deg/s, boosted 33 / 70 / 27.
- **`sc-items-ship-components`: `flight` sheet** (`FlightControl`, `Afterburner`): the flight controller's legacy `IFCSParams`.
- **`sc-resources`: `CargoQuantity::from_ptr`** projects a `SBaseCargoUnitPtr`. `sc_crafting::cargo_quantity_from_ptr` now delegates to it.

### Changed

- **`sc-items-ship-components`: `ShipComponentKind` gains** `ShieldController`, `Armor`, `MainThruster`, `ManeuverThruster`, `LifeSupportGenerator`, `FlightController`, `FuelTank`, `QuantumFuelTank` and `JumpDrive`. The collection now covers them, and exhaustive matches need the new arms.

- **`sc-items`: `Item` gains `tags` and `required_tags`** (`AttachDef.Tags` / `RequiredTags`, split on spaces), so struct literals need them.
- **`sc-weapons`: `LoadoutContext::power_per_slot` is replaced by `power: Option<WeaponPower>`.** `effective_dps` no longer scales burst DPS linearly with power: power changes how long an energy weapon fires and refills, not its rate or damage.
- **`sc-weapons`: sequence fire rate = entries / max(Σ entry delays, slowest inner cooldown)**, the client's per-barrel gating and erkul's rule. It was `min(first delay, inner rate)`; the BEHR ballistic repeater now fires 750 rpm, not 500.
- **`sc-weapons`: sequence heat = the inner actions' `heatPerShot` × the sequence rate.** It was `heatRateOnline`, which the client doesn't read on the shot path. The BEHR repeater now overheats after 10 s (125 shots), as erkul shows, not 4.2 s.
- **`sc-items-ship-components`: `Thruster::fuel_burn_rate_per_10kn` (the legacy float) is replaced by `fuel_burn_per_10kn`**, read from `fuelBurnRatePer10KNewtonRN` in SCU. That is the field the client burns.
- **`sc-items`: `Item` gains `mass`** (`SEntityPhysicsControllerParams.PhysType.Mass`, kg) and no longer derives `Eq`.
- **`sc-extract` / `sc-vehicles`: `hull_mass()` sums every part's mass**, not just the root's. The Skylark's 11 detachable panels add 115.5 kg; the Centaurus has none.

## [v0.26.0] - 2026-10-18

### Added

- **`sc-mining`: beam cuts in the simulation.**
  - `LaserControl` gains `firing` (on before the first tick). A cut beam sends no new hits, but the hit time already queued on the rock keeps draining at the laser's current throttle and distance (client 4.10.197: the drain has no firing check).
  - Hit queues are per laser.
  - A laser's modifiers stay on the rock until `modifier_persistence_time` (0.25 s) after its last hit drains, then come off until the next hit.
  - `ModifiedRock::with_lasers(ruleset, rock, setup, contributing)` gives the rock with only some lasers' modifiers on.
  - The simulation caches these rocks per timeline span and hitting set.
  - Each laser has its own hit consistency, and the wave's damping is the mean over the lasers that delivered hit time that tick.
  - `LaserSample` gains `firing`, `queued_s` and `contributing`.
  - With every beam always on, results are bit-identical to v0.25.0, checked by trace fingerprints over solo and crew setups, three tick / hit-interval pairs and three controllers.

### Changed

- **`sc-mining`: `ModifiedRock` carries a private field** (its modifier sources), so it can no longer be built as a struct literal. Build it with `ModifiedRock::new` or `with_lasers`. A deserialized `ModifiedRock` has no sources and ignores beam cuts.
- **`sc-mining`: `LaserControl` and `LaserSample` gain fields** (`firing`; `firing`, `queued_s`, `contributing`). Struct literals need them.

## [v0.25.0] - 2026-10-18

### Added

- **`sc-mining`: what an overcharge keeps** (client 4.10.197). The danger
  pool at fracture drops pieces. A fracture keeps every `base` piece plus
  the first `round(n * (1 - danger))` of the others in mesh order, and the
  dropped pieces' ore is lost. `Shape::kept_pieces(danger)` and
  `Shape::yield_fraction(danger)` give the count and the share of the ore
  left; `Piece` gains `base`. Probe: `mining_overcharge_probe`.
- **`sc-mining`: per-laser throttle with the client's lerp.** Each laser's
  throttle follows its own setting by `clamp(throttleLerpSpeed * dt,
  throttleMinimum, 1)` per tick (`LaserPower::next_throttle`).
- **`sc-mining`: distance per tick.** A controller can move each laser
  (`LaserControl::distance_m`), and the beam's range falloff is taken there
  each tick (`LaserPower::power_at`).
- **`sc-mining`: active modules over time.** `Setup::activations` lists
  `ModuleActivation { laser, module, start_s }`. `Timeline::new(ruleset,
  rock, setup)` turns them into a rock per stretch: modifiers and power
  multiplier apply over `[start, start + lifetime)`, with uses capped by
  charges. `simulate_timeline` runs an attempt over a `Timeline`.
  `Trace::lasers` records each laser per tick, and `Sample` gains `energy`.
- **`sc-items-mining`: `MiningModule::lifetime_s()` / `charges()`**.

### Changed

- **`sc-mining`: `Spawn::fracture` and `Spawn::fracture_odds` take
  `danger_pool`** (before the seed / run count). Only the kept pieces spawn,
  and each element fills them at its parent share. Pass `0.0` for the old
  clean-fracture result.
- **`sc-mining`: `Throttle` sets every laser.** The trait is now `fn
  throttle(&mut self, view, lasers: &mut [LaserControl])`: set each laser's
  `throttle` (and optionally its `distance_m`). `View` gains `throttles`,
  each laser's throttle now. `Fixed` and `Player` set every laser alike.
  With the lerp a `Player`'s results shift slightly; `Fixed` results are
  unchanged up to float rounding.
- **`sc-mining`: `Setup` gains `activations`** and **`LaserPower` gains
  `throttle_lerp_speed`, `distance_m`, `power_in_range` and the beam's
  `full_damage_range_m` / `zero_damage_range_m`.** Struct literals need the
  new fields (`..Default::default()` works for `Setup`).
  `ModifiedRock::new` still takes the setup as fitted, without activations.

## [v0.24.0] - 2026-10-17

### Added

- **`sc-mining`: `FractureBlast`**, the explosion every fracture makes, a
  clean one included. Radii, damage and push are scaled from
  `defaultExplosionParams` by the rock's volume, composition
  (`explosion_multiplier`), shatter-damage modifier and the danger pool at
  the moment of fracture (client 4.10). `radius_max` at the current danger
  pool is the HUD's striped zone on the mining distance gauge. Build one
  with `FractureBlast::new(ruleset, volume, explosion_multiplier, shatter,
  danger_pool)` or `Rock::fracture_blast(ruleset, shatter, danger_pool)`.
  `damage_at(distance)` / `damage_falloff` give what an item or other
  non-vehicle target takes: full inside `radius_min`, then falling with the
  squared distance to 0 at `radius_max`. A ship's hull takes no distance
  falloff, so it takes the full `damage` anywhere in reach. `pressure_at`
  gives the push, which falls off linearly.

### Changed

- **`sc-mining`: `Ruleset`** gains `danger_pool_factor` and `blast:
  BlastParams` (min/max radius, pressure, damage from
  `mineableExplosionParams.defaultExplosionParams`), and
  **`ModifiedRock`** gains `shatter_damage: Combined`, folded from the
  lasers', modules' and gadgets' `shatterdamageModifier`. Code that builds
  either struct by literal must set the new fields.

## [v0.23.0] - 2026-10-16

### Added

- **`sc-locations`: `ObjectContainers::walk`** cooks only what given root
  socpaks reach (level by level, each level read in parallel) and hands
  every decoded member to a visitor, so a caller reads other components in
  the same pass. `ObjectContainers::nesting` lists every placement that
  includes a socpak, named or not; `ObjectContainers::parent_entity`
  resolves a placement's `parentGUID`.

### Changed

- **`sc-gathering`: `ProviderLocations::cook(&AssetSource, &RecordStore)`**
  walks only the object containers of the solar systems the `MegaMap`
  records list: about 9 s and 0.8 GB over the DCB parse on LIVE, instead of
  a full `ObjectContainers::cook` (about 200 s) plus a second pass.
  `ProviderLocations::cook_from` takes other roots. A provider now applies to
  the nearest named placement above its socpak, so nested fields get a place
  (the Nyx belts map to Nyx, Pyro's Lagrange clouds to their Lagrange
  points), and every provider in a socpak counts (Yela's ring). The places
  that only the old full walk found come from content no live system
  includes. `provider_at` is replaced by `providers_at`, which returns every
  provider at a place. `compose` takes `HashMap<String, Vec<Guid>>`.
  `COOK_SCHEMA_VERSION` is now 2.
- **`sc-locations`: `ObjectContainers::cook` reads the socpaks in parallel**
  (about 16 s instead of 200 s on LIVE), with the same result.

## [v0.22.0] - 2026-10-16

### Changed

- **`sc-mining`: `simulate` meters hits through the client's hit queue.**
  Each laser's hits wait in a queue, and every rock update drains at most
  `HIT_DRAIN` (1.2) updates' worth of hit time, at the throttle set then.
  The queue holds `HIT_QUEUE_CAP_S` (1 s); hits beyond that are dropped.
  `SimConfig` gained `hit_interval_s` (default 1/30 s), and `tick_s` is now
  the rock's update step. When hits arrive at a different rate than the rock
  updates, ticks alternate between strong and weak, and the instability wave
  amplifies the strong ones even at the balance throttle. The defaults (both
  1/30 s) give the same results as before. Code constructing `SimConfig`
  literals must add the field.

## [v0.21.0] - 2026-10-15

### Added

- **`sc-extract`: render inputs for 3D models.** `MeshGeometry::read` reads a
  geometry file and its stream companion into everything needed to draw it:
  positions, normals, tangents, UVs and vertex colours, the triangle list,
  `Submesh`es (material index, node, index range), the node tree and the
  `.mtl` it names. `Material::read` parses a `.mtl` into `SubMaterial`s
  (shader, `StringGenMask` features, textures by slot, `LayerBlend` layers,
  public params). `Texture::read` reassembles a split DDS (`.dds` + `.1`…`.8`)
  and its separate gloss texture (`.a` + `.1a`…`.8a`) into complete DDS files;
  `Texture::is_srgb` reports the engine's sRGB-read flag (set on colour and
  blend maps, which the block formats cannot express).
  `MeshGeometry::material_path` resolves a bare `MtlName` (no folder) next to
  the geometry file. `Skeleton::read` reads a `.chr`'s bones (both
  `CompiledBones` layouts) in model space, for parts attached to bones.
  `MeshGeometry::bone_weights` carries a `.skin`'s per-vertex skinning
  (`BoneWeights`: up to eight joints into its own bone list, weights summing
  to 255). `CharacterDefinition::read` parses a `.cdf` (base model plus `CA_SKIN` /
  `CA_BONE` attachments). Probe: `render_assets_probe`.
- **`sc-items-visuals` (umbrella feature `visuals`): item render recipes.**
  `Visuals` holds, per item, the geometry node tree with its tagged
  variants, the material node, the skin tag (`geometryTags`), the ports with
  their attach helpers and offsets (and the attached item's own helper,
  `ItemOffsetHelperName`) or whether the attached item is skinned to the
  item's skeleton (`Port::skinned`: a body's head, a head's hair, worn
  armor), the default loadout and the inventory grid cell;
  `Visual::look` resolves the geometry, material and tint palette for the
  item's tags. `Palettes` reads the `TintPaletteTree` records.
  `InventoryView` reads the inventory's orientation and light-group tables
  and the light rigs, and picks an item's entries by type, sub type and
  required tag. Probe: `visual_probe` re-derives the values sc-item-render
  calibrated against in-game screenshots. `Visuals::scene` assembles an
  item for drawing (`Scene`): its `.cdf` parts, what hangs on its ports
  (the default loadout or the caller's `Attached` items), skinned children
  sharing the parent's skeleton, and the variant tags per part (`Body`, the
  stored prop unless worn, port flags); what it cannot resolve comes back as
  `SceneNote`s. Probe: `scene_probe`.

### Changed

- **`sc-extract`: `MeshNode` gained `transform`** (the node's 3 × 4 placement
  relative to its parent). Code constructing `MeshNode` literals must add it.

## [v0.20.0] - 2026-10-15

### Added

- **`sc-discovery`: launcher patch state.** `Installation::patch_state()`
  reads the launcher log, the launcher store and `build_manifest.id` afresh
  and returns `PatchState::Settled`, `Patching(LauncherRun)` (a launcher
  install / update / verify run is open on the install, possibly paused) or
  `Unsettled` (`RunDidNotComplete`: the last run that wrote files failed, was
  cancelled or died; `NotTheRecordedBuild`: the store records another build
  than the manifest). The launcher rewrites `Data.p4k` in place and moves
  `build_manifest.id` to the new build minutes before the patch ends, so check
  before reading the p4k or writing into the install. `launcher_runs(path)`
  lists every run in a launcher log with its kind, target label, start time,
  whether it wrote files and how it ended.

### Fixed

- **`sc-discovery`: log fallback reads launcher 2.14+ lines.** The
  `[Pipeline]`, `[PatcherPhase]` and `[InitialDownloadPhase]` install lines
  that replaced `[Installer]` are recognised again, so the log fallback finds
  installs patched since April 2026 that were never launched.
- **`sc-discovery`: the launcher store key is scanned once per process.**
  Repeated store reads no longer stream the ~430 MB `app.asar` each time; a
  rotated key triggers one fresh scan.
- **`sc-regen` skips an install the launcher is patching**, and fails the run
  when the build changed while the generator read it.

## [v0.19.0] - 2026-10-13

### Added

- **`sc-items-mining`: mining modules and gadgets** (umbrella feature
  `mining-items`, module `mining_items`). `MiningModules` /
  `MiningGadgets::build(&Datacore, &Items)` read each module's power
  multiplier per laser fire action (`MiningModule::damage_multiplier(i)`; the
  Surge is x1.5 on the fracturing beam and x1.0 on extraction), its mining
  modifiers, inert filter and activation (`Passive`, or `Active` with
  duration and uses), and each gadget's rock modifiers. The shared
  `MiningModifiers` / `FloatModifier` types keep each value's kind
  (multiplicative or additive), as the client combines them differently.
- **`sc-items-ship-weapons`: mining-laser stats.** `ShipWeaponStats::mining`
  (`MiningLaserStats`) carries every beam (`MiningBeam`: energy per second,
  `full_damage_range` / `zero_damage_range`, hit type), the fracturing and
  extraction beam (`fracture_beam()` / `extraction_beam()`), the throttle
  minimum and lerp speed, `uses_power_throttle`, the laser's own mining
  modifiers and inert filter, and its number of module slots.
  `MiningBeam::falloff(distance)` is the client's range falloff: full power up
  to the optimal range, linear to 0 at the maximum range, no bonus closer in.
- **`sc-mining`: the rock side of mining** (umbrella feature `mining`,
  module `mining`). `Rulesets` / `Elements::build(&Datacore, &Resources)`
  read `MiningGlobalParams` and `MineableElement` (with densities). `Rock`
  computes a rock's resistance, instability, optimal window, mass and SCU from
  the composition the scanner lists; `ModifiedRock::new(ruleset, rock, setup)`
  applies a `Setup` (lasers with modules, gadgets) and answers breakability
  (`max_mass`, `is_breakable`), the balance throttle, time to the window and
  in it. `simulate` runs the charge bar tick by tick with the instability
  wave, hit consistency and both breaking pools; `difficulty` runs it many
  times with a `Player` model. `Laser::extraction_scu_per_s` gives extraction
  speed. Checked against in-game scans and Mort13's Breakability Chart
  (`mining_rocks_probe`).
- **`sc-mining`: rock spawns and fracture trees.** `RockTypes::build`
  (every `HarvestablePreset` mineable: scale range, meshes, composition),
  `Compositions::build` (`MineableComposition` with `Composition::roll`, the
  client's spawn roll), `Shapes::build(&AssetSource, &RockTypes)` (each
  rock mesh's `Shape`: the pieces it breaks into and theirs, with
  `cracks_to_collect` / `collectable_pieces`), and
  `RockType::geometries_for(&Tags, geometry_tags)` (which meshes a provider
  entry spawns). `Spawner` rolls rocks as the client does and `Survey`
  summarises how a setup fares on them, the pieces of a fracture included.
  `Spawn::fracture` / `fracture_odds` split a rock's elements across its
  pieces as the client does; `Composition::roll_with_quality` with a
  `QualityRoll` rolls each entry's quality (`Entry::quality`), and
  `Composition::odds` gives each part's chance and share. Sampling functions
  take a `seed` that picks one draw (the game seeds per spawn location at
  runtime); the odds functions take none. Checked against a fractured iron
  asteroid's pieces and the scanned qualities (`mining_mesh_probe`,
  `mining_spawn_probe`, `mining_fracture_probe`, `mining_quality_probe`).
- **`sc-extract`: `Mesh`.** `Mesh::read(&AssetSource, path)` reads an IVO
  geometry file's node tree with the volume each node's triangles enclose.

### Changed

- **`sc-items-ship-weapons`: `ShipWeaponStats` has a new `mining` field**
  (`None` for guns). Code that builds the struct with a literal must add it.
- **`sc-gathering`: `GatherableElement` has a new `geometry_tags` field**
  (the provider entry's model tags, which pick the rock's mesh). Code that
  builds the struct with a literal must add it.

## [v0.18.1] - 2026-10-13

### Bindings

- Regenerated from SC 4.10.2-live.12913470 (`datacore/4.10.2-live.12913470`), since `datacore/4.10.2-live.12881860`.

## [v0.18.0] - 2026-10-11

### Added

- **`sc-extract`: stale bindings are visible in release builds.**
  `Datacore::unknown_record_types() -> &[UnknownRecordType]` lists the DCB
  record types the generated bindings have never seen, with how many records
  of each were skipped. `Datacore::parse` logs the game build the bindings
  came from on every parse, and a `warn!` naming the unknown types when the
  list is non-empty. Previously release builds dropped those records without
  a trace; debug builds still panic.
- **`tools/sc-regen`: bindings regen without anyone running it.** A
  scheduled task notices a new installed game build, regenerates in its own
  worktree off `origin/main`, runs the tests and smoke examples, and opens a
  PR with a change report (record types added/removed, bucket sizes). A
  safe regen (LIVE, checks green, no record type removed, no bucket drift)
  merges itself once CI passes; the rest wait for review.
- **Releases cut themselves.** `.github/workflows/release.yml` tags a merged
  regen `datacore/<label>` and then releases `sc-holotable/vX.Y.Z`
  (CHANGELOG commit, tag, GitHub release); "Run workflow" releases work
  without a regen.

### Changed

- **Consumers pin `sc-holotable/v*` only.** `datacore/*` tags now just mark
  which commit's bindings came from a game build; a regen ships as a library
  release.

### Removed

- **`tools/regenerate.ps1`** — replaced by `sc-regen`.
- **`tools/release.ps1`** — replaced by `release.yml`; there is no local
  release path any more.

### Fixed

- **`sc-discovery`: no launcher label for a build it doesn't describe.** The
  launcher store labels channel slots, so a LIVE folder renamed to PTU (to
  seed a PTU patch) took the PTU label while still holding the LIVE build.
  `Installation::launcher_version_label` is now `None` when the label's
  changelist differs from the manifest on disk.

## [v0.17.0] - 2026-10-11

### Added

- **`sc-missions`: NPC spawn counts.** `NpcSlot::spawn_counts:
  Option<NpcSpawnCounts>` (`group_size`, `max_concurrent`, `max_spawns`
  from `AutoSpawnSettings`) and `NpcSlot::character_tags: TagBag`
  (`positiveCharacterTags`: archetype + faction). Previously an NPC slot
  carried no count at all; consumers parsed `x N` out of designer phase
  names, which disagree with the data on ~6% of named slots. Proven by
  `examples/npc_spawns.rs` (every NPC slot on 4.10 LIVE carries counts).
- **`sc-missions`: `Mission::integer_properties`** — every integer-valued
  mission property by variable name, resolved across template → handler →
  contract → sub-contract (most-specific wins), not gated on a text token.
  Carries the engine flags a mission never prints, notably the crimestat
  signal `DontHarmAllies` / `DontHarmCivs`: 172 contracts on 4.10 LIVE
  override a template's flag to 0, which a template-only read gets wrong.
  Proven by `examples/dont_harm.rs`.
- **`sc-missions`: `TagBag::archetypes` and `TagBag::npc_classes`** —
  `AI ▸ Archetype ▸ *` (`PU_Soldier`, `PU_CQC`, …) and `AI ▸ NpcClass ▸ *`
  (`Light` … `Boss`) classifiers for character tags.
- **`sc-missions`: event ladders and points.** `Missions::events: Events`
  — each limited-time event (`ScenarioProgress` record) with its ladders:
  the overall one and the category ones (Transport / Collection / Defense),
  each with its reward tiers (`min_points`, badge).
  `MissionRewards::event_points: Vec<EventPoints>` — what a contract adds:
  overall `points` (`ContractResult_ScenarioProgress.PointsToAward`),
  `split_for_party` (`splitPointsForParty`, overall ladder only), and
  per-category `ladders` (the contract's completion-tag counts for the
  event's ladder tags; never split). On 4.10 LIVE, RSI Discovery Month has
  31 point contracts, each feeding the overall ladder and one category
  ladder; 3 split the overall points. Proven by `examples/event_points.rs`.

- **`sc-missions`: `OtherReward::VehicleRental`** — `ContractResult_VehicleRental`,
  new in the 4.10 bindings (Discovery Month's Constellation rental offer).

- **`sc-extract`: `examples/dcb_xml_export.rs`** — dumps every DCB record to
  XML for grepping data the bindings don't model yet.
- **`sc-extract`: `LocaleMap::resolve_name` and `is_placeholder`** — name
  resolution that treats empty text and CIG's `<= PLACEHOLDER =>` sentinel
  as unresolved (previously private to sc-crafting).

### Changed

- **`sc-missions`: `Ships::display_name`** returns `None` for placeholder
  names instead of `<= PLACEHOLDER =>` (it showed up in rendered ship pools).
- **`sc-missions`: NPC `SlotGroup::concurrent_range`** is now the slot's
  `max_concurrent` instead of a constant `(1, 1)` (still `(1, 1)` when no
  spawn settings are attached).
- **`sc-missions`: `OtherReward::ScenarioProgress` removed** — those
  rewards are now typed in `MissionRewards::event_points`.

## [v0.16.0] - 2026-07-03

### Added

- **`sc-holotable`: `missions-payout` umbrella feature** — passes through
  sc-missions' `payout` feature (`UecCurve` / `Mission::estimate_uec`, backed
  by the `gamemode` sc-extract pools) which previously had no umbrella
  passthrough, forcing consumers to hardcode the uecCurve constants. Kept
  separate from `missions` so contract-only consumers don't pay the gamemode
  extract cost; included in `full`.

## [v0.15.0] - 2026-07-03

### Added

- **`sc-extract::RecordCollection`** — the uniform read contract over every
  GUID-keyed cooked collection: `get(&Guid)` / `len` / `iter() -> (&Guid, &Item)`
  plus provided `is_empty` / `contains` / `values` / `guids`. Implemented by
  `Items`, `Tags`, `Manufacturers`, `Resources`, `Providers`, `Locations`,
  `Blueprints`, `Missions`, and the four `sc-items-*` stat sheets. Every
  collection crate re-exports the trait next to its collection;
  `sc_holotable::prelude` includes it. Normative spec: `docs/CONVENTIONS.md`
  (new — the API-conventions contract, checked in alongside the sweep).
- **`sc-missions`: hauling cargo manifests.** `Mission::cargo: Vec<HaulingLeg>` —
  one leg per `HaulingOrderContent_Resource` (commodity `ResourceType` GUID +
  min/max SCU + max box size), read from `MissionPropertyValue_HaulingOrders`
  across the template `contractProperties` and handler / contract / sub override
  layers, with an objective-tree fallback (`ObjectiveHandler_Hauling`) for
  procedural broker contracts. `HaulingLeg::commodity` / `commodity_name` join
  the leg to the `sc-resources` catalog (new dep). Split-delivery contracts
  (`SingleToMultiN` / `MultiNToSingle`) intentionally carry one leg per
  endpoint; validated on live data that leg counts match endpoint counts (no
  cross-layer duplication — see `examples/hauling_dup_check.rs`).
- **`sc-missions`: `Mission` is serde-capable.** The full facet tree
  (`MissionOrigin`, `MissionRewards`, encounters, prereqs, vars, `HaulingLeg`, …)
  derives `Serialize`/`Deserialize`; generated enums round-trip as DCB strings.
- **`tools/sc-cargo-viewer`** — new workspace member: 3D viewer for ship cargo
  grids + interior wall boxes (internal validation tool for the cargo-grid
  geometry pipeline).
- **`sc-locations::object_containers`** — one tolerant socpak placement-graph walk
  (`ObjectContainers::cook`) that the location-domain socpak products project from,
  replacing the parallel scanners. `ObjectContainers` is a navigable graph:
  `get` / `iter` / `placements_of(guid)` / `by_mission_crc` / `chain_of` /
  `parent_of` / `global_position` / `realized_socpaks` / `locations_in`, over a
  public `Placement` (`starmap_guid` / `position` / `orbit` / `socpak` /
  `entity_name` / `is_mission_leaf`) keyed by `PlacementId`. It is
  `Serialize`/`Deserialize` (persists `placements`; rebuilds indices on load), so a
  cooked graph re-`join`s into a `Universe` without re-walking the socpaks.
  `normalize_socpak_path` is public — the canonical key form for any consumer
  joining on socpak paths (`sc-gathering` uses it).
- **`sc-locations::Universe`** — the join of the DCB StarMap (`Locations`) and the
  socpak placement graph (`ObjectContainers`). `Universe::join`, lookups
  `by_guid` / `by_class_crc` / `by_mission_crc` / `by_name`, and the logical graph
  (`roots` / `parent` / `children` / `ancestors`) as `Place`s. `Place` exposes both
  facets: **direct** accessors (`name_key`, `position`, `kind`, `socpak`,
  `entity_name`) and opt-in derived helpers (`name` / `display_name` for
  nearest-named-ancestor resolution, `global_position` for a system-global
  coordinate composed up the containment chain, `anchor_position` for the
  parent-body fallback).

### Changed (breaking)

- **API-consistency sweep to the `RecordCollection` contract.** Canonical
  accessors are now trait-only — the inherent `get` / `iter` / `len` /
  `is_empty` copies were removed from every collection (bring the trait into
  scope: `use sc_extract::RecordCollection;` or the crate-local re-export).
  `iter()` yields `(&Guid, &Item)` pairs everywhere; value iteration is
  `values()` (replacing `Manufacturers::all()`, `Gathering::providers()`, …);
  `get` borrows its key everywhere (`Missions::get(Guid)` → `get(&Guid)`).
- **`sc-gathering`: `Gathering` → `Providers`** (per the one-noun rule;
  `provider()` → trait `get`). `Foundations` / `HolotableSnapshot` carry the
  new type; the serialized shape is unchanged.
- **`sc-gathering`: `ProviderLocations::cook` / `compose` take
  `&ObjectContainers`** (were `&LocationContainers`), following the
  `sc-locations` replacement below.
- **`sc-manufacturers`: `Manufacturer::{name_key, description_key}` are
  `Option<LocaleKey>`** (were `Option<String>`), per the typed-locale rule.

### Fixed

- **Place ↔ socpak binding on SC 4.8** — the pre-4.8 `SNavPointObjectMetadataParams`
  scan returned 0 bindings after the component was renamed `SObjectMetadataParams`.
  The tolerant placement graph fixes this and extends coverage to nested body OCs
  (`sc-gathering` now resolves providers again).
- **Mission-CRC stragglers** — locations whose `starmapRecord` sits on a
  non-`SObjectMetadataParams` node (e.g. MIC-L1 Shallow Frontier Station on `<Elem>`)
  now resolve, via the graph's `first_attr`-style search across all descendants.

### Removed

- **`MissionCrcCatalog` / `MissionLocation`** — superseded by
  `Universe::by_mission_crc` (a `Place` with both name and position). The consumer
  (sc-cargo-planner) is migrated; the `crc_catalog` example is dropped.
- **`LocationContainers`** — superseded by `ObjectContainers` (`realized_socpaks` /
  `locations_in` / `placements_of`) and `Universe` (`Place::socpak`). The
  in-workspace consumer `sc-gathering` is migrated; the throwaway `containers_dump`
  example is dropped.
- **`sc-weapons::WeaponError`** — dead error enum (defined, never returned)
  deleted, per the error policy in `docs/CONVENTIONS.md` §6.

## [v0.14.0] - 2026-06-08

### Added

- **Per-itemtype base-stat T1 crates + crafting product stats.** Four new data
  crates expose the *base* stats a crafted item declares, read from the entity's
  typed component structure:
  - `sc-items-fps-weapons` — FPS weapons (fire rate, damage, spread, recoil, magazine).
  - `sc-items-armor` — character armor (temperature/radiation resistance, per-type damage resistance).
  - `sc-items-ship-components` — coolers / power plants / quantum drives / shields / radars (integrity + per-domain stats).
  - `sc-items-ship-weapons` — ship guns + mining lasers (integrity + per-shot / beam damage).

  `sc-crafting` ties them to recipes: `GameplayStat` (the typed gameplay-stat
  vocabulary, mapped from a GPP's **record name** — never its churning GUID —
  with build-time drift validation), `GameplayProperty::stat()`, the
  `ProductStatSource` trait (one impl per domain), and
  `Blueprints::product_stats(entity, &gp, &source, quality) -> Vec<ProductStat>`,
  which aggregates a recipe's per-slot modifiers (additively, the in-game rule)
  and applies them to the item's base value. Verified to the decimal against the
  SC Crafter (scmdb) reference across all four domains. The umbrella
  `sc-holotable` exposes every surface behind `fps-weapons` / `armor` /
  `ship-components` / `ship-weapons` features (all pulled by `crafting`).

## [v0.13.0] - 2026-06-07

### Added

- **`sc-crafting`: per-material crafting-effect surface.** `Cost::Select` now
  carries `name_info: Option<SlotName>` (the slot label — "Frame", "Cabling",
  "Power Regulator", …) and every cost node carries `context: Vec<CostContext>`,
  exposing the gameplay-property modifiers that were previously dropped. New
  types: `SlotName`, `CostContext` (`GameplayPropertyModifiers` /
  `QuantityMultiplier` / `ResultCompositionInclusion` / `Other`),
  `CompositionInclusion`, `GameplayPropertyModifier`, `ValueRange`
  (`Linear` / `LinearIntegerAdditive` / `Other`), `ModifierValue`. Quality
  interpolation helpers: `ValueRange::{quality_band, contains, evaluate}`,
  `GameplayPropertyModifier::evaluate(quality)`, and
  `Cost::{context, gameplay_property_modifiers}` (subtree roll-up). This is the
  data a consumer needs to render a slot/material/quality crafting calculator.
  See `docs/sc-crafting.md` § "Update 2026-06-07".

## [v0.12.0] - 2026-06-06

### Added

- **`sc-missions`: contract enrichment — every `Mission` now carries its
  display-and-grouping facets.** `category` (the `MissionType` — SCMDB's "Mission
  Type"), `faction` (reward-or-prerequisite reputation faction), `difficulty`
  (the four `ContractDifficulty` axes + profile + weights), `buy_in`,
  `time_to_complete`, `mission_span` localities (now with a typed
  `LocationRef::kind` via `sc-locations`), and `grants_completion_tags`.
  `Missions::prerequisite_missions` walks a contract's required tags back to the
  missions that grant them (the mission-chain graph).

- **Reputation + mission-type registries on `Missions`.** `factions`
  (`FactionReputations` → `FactionRep`), `rep_standings` (`ReputationStandings` →
  `Standing`), and `mission_types` (`MissionTypes` → `MissionTypeInfo`) resolve
  the GUIDs a contract references to stable record names + localizable display
  keys. Reputation *prerequisites* now surface as `PrereqView::Reputation`,
  including career-contract gates (handler faction + contract min/max standing).

- **`~mission(...)` runtime-marker resolution.** `Missions::title_text` /
  `description_text` substitute the engine's `~mission(Token|Fmt)` markers in a
  contract's title/description: reputation rank (from the rep gate), cargo grade
  and numeric quantities (from the contract's `MissionProperty` values), and
  location-query facets (system · setting, from the `TagSearch` tags). Values the
  contract pins render verbatim; values the engine finalizes at spawn (a query
  scope, a gated / multi-option pick) render in `[brackets]`. Backed by
  `Mission::variables` (the resolved non-spawn `MissionProperty` map) with
  `MissionVar` / `VarOption`, plus `Missions::unresolved_markers`.

### Fixed

- **`Mission::time_to_complete` is minutes, not seconds.** The field and its doc
  comment were mislabeled as seconds; the DCB stores a bare minute value.
  Verified against the raw records — no numeric change, only the unit is
  corrected.

## [v0.11.0] - 2026-06-03

### Added

- **`sc-locations`: new crate — typed surface over `StarMapObject` records.**
  The universe's stable places (2,054 in LIVE: systems, planets, moons, landing
  zones, rest stops, stations, outposts, mining claims), the canonical "record
  type with no typed domain crate" getting one.

  - **`Location`** — materialized struct: localized `name`/`description`/
    `callouts` keys, typed `LocationKind` category, `nav_icon`, `respawn`,
    hierarchy `parent`, `jurisdiction`.
  - **`LocationKind`** — typed category enum (21 variants from
    `StarMapObjectType.name` + `Unrecognized` fallback), `from_dcb_str` /
    `as_dcb_str`. The category is the StarMapObjectType, not the nav icon (e.g.
    Levski is `Manmade`, not `LandingZone`).
  - **`Locations`** — index by GUID **and by class-CRC**:
    `by_crc(crc) -> Option<&Location>` / `guid_by_crc` resolve an EntityGraph
    `subject_id` to a typed location (verified: `3723364946` → "Levski").
    Hierarchy via `parent_of` / `children_of` / `ancestors` (cycle-guarded).
    Derived indices rebuild on deserialize (no snapshot bloat).
  - Whole feature closure is one flag: `sc-extract[starmap]`. Wired into
    `Foundations` + `HolotableSnapshot` (cook version 2 → 3) and the
    `sc-holotable` prelude (`Location`, `LocationKind`, `Locations`).

- **`sc-extract`: class-CRC resolution (`class_crc` + `CrcIndex`).** Star
  Citizen's EntityGraph gRPC service identifies records on the wire by a u32
  CRC (`class_guid_crc`, `guid_hash_crc`, resource-descriptor `resource_id`)
  rather than the full GUID. The CRC is `crc32c(guid.as_bytes())` — CRC32C over
  the GUID's 16 storage-order bytes (reverse-engineered, verified byte-exact
  against live `(guid, crc)` pairs).

  - **`class_crc(&Guid) -> u32`** — the forward function.
  - **`CrcIndex`** — reverse `crc → guid` over the **whole DCB record set**,
    built from a `RecordPaths` (`from_paths`, recommended) or a live `Datacore`
    (`from_datacore`). Derived data, not serialized: rebuilt on demand from the
    already-snapshotted `RecordPaths`, so it adds nothing to snapshot size.
    Collisions are logged (`warn`) but tolerated. Both are re-exported from the
    `sc-holotable` prelude.

- **`sc-items`: item-scoped class-CRC lookups.** `Items` now carries a reverse
  `class_crc → Item`/`Guid` index — `Items::guid_by_crc` and `Items::by_crc`
  (the latter returns `&Item`, which the global `CrcIndex` can't). The forward
  `sc_items::class_crc` is re-exported from `sc-extract`. The reverse index is
  rebuilt on deserialize, so it doesn't bloat the `Items` snapshot.

### Fixed

- **`sc-crafting`: two `redundant_closure` clippy lints** (`.map(|e|
  build_effect_kind(e))` → `.map(build_effect_kind)`), surfaced by the rust 1.94
  clippy. Internal only — no behavior change.

## [v0.10.0] - 2026-05-31

### Added

- **`sc-items`: `catalog` module + two-tier `ItemCatalog` index.** A
  gear catalog that recovers the design ↔ model ↔ colorway relationship
  CIG doesn't model cleanly, in two tiers so a UI can render either a
  whole matching design or a single item with its colorways:

  - **`Collection`** — the models that read as the **same design**:
    "Geist Armor" helmet + arms + core + legs; a gun with its magazine.
    Carries a human `name` ("Geist Armor") and its member model ids.
  - **`Model`** — one design + one slot: "Geist Armor Helmet" and all
    its colorways; "LH86 Pistol" and its paints; "LH86 Magazine" on its
    own. Carries `base: Guid` + `members: Vec<Guid>` (base first — the
    plain "design + slot" item, else a "…Base" default, else CIG's
    canonical first colorway `…_01_01_01`, else shortest name),
    `item_type`/`item_sub_type`, and an optional `collection` link.

  Classification is driven by the **display name** — the signal users
  actually read — not by CIG's `Armor / FPS / Set / …` tag, which proved
  unreliable (one set tag bundles visually-unrelated models: the
  `FieldRecon` tag mixes Geist, Field Recon, and FBL-8a helmets). The
  design name is the base display name's words up to the slot noun
  (Helmet/Arms/Core/…, known from `item_type`): "Geist Armor Helmet" →
  "Geist Armor". Colorways trail *after* the slot noun, so they fold
  into one model regardless of how the colorway or underlying record is
  named. A `Model` is `(design, item_type, item_sub_type, size, grade)`;
  a `Collection` is `(category, design)`. The `size`/`grade` split (from
  `SItemDefinition`, now surfaced on `Item`) keeps distinct ship-weapon
  size classes apart — "Deadbolt I Cannon" (S1) and "Deadbolt V Cannon"
  (S5) are separate models under one "Deadbolt" collection — robustly,
  where parsing the display numeral would fail ("Omnisky IX" is S3).
  Weapons/clothing have no slot noun, so their design is the leading word
  (grouping a gun with its magazine, or a cannon's whole size ladder).

  Scope: a **gear** catalog (armor, clothing, weapons), built over
  [`Items`] and restricted to real inventory items
  (`is_inventory_item()`). Excluded: non-inventory attachables (NPC
  archetypes, seat-access, doors, tattoos); non-gear items (ship
  components, world props); and dev-template items with placeholder
  names (`<= PLACEHOLDER =>`).

  API:
  ```rust
  let catalog = ItemCatalog::build(&items, &paths, &locale);
  catalog.model_of(guid)              // -> Option<&Model>      (item + colorways)
  catalog.collection_of(guid)         // -> Option<&Collection> (the design)
  catalog.models_in(collection)       // iterate a design's models
  catalog.members_of_collection(col)  // iterate every member of a design
  catalog.base_of(guid)               // -> Option<Guid>
  model.variants() / model.is_solo()
  ```

  Verified against live SC DCB (SC 1.0): the polluted `FieldRecon` tag
  dissolves into the "Geist Armor", "Field Recon Suit", and "FBL-8a"
  designs a user would actually name; mixed-type models and
  non-inventory models are both 0. Classification needs only `&Items` +
  `&LocaleMap` — no tag tree, so sc-items no longer depends on `sc-tags`
  (`&RecordPaths` is used only to pick a model's base/header). serde-clean
  — round-trips through `ProcessedSnapshot`.

## [v0.9.0] - 2026-05-31

### Added

- **New crate `sc-resources`** — typed catalog over the DCB's
  `ResourceType` records (`libs/foundry/records/resourcetypedatabase/`).
  Surfaces `Resources::build(&RecordStore)` + GUID lookup +
  `refined_version_of()` graph walk + `RecordVisitor` impl for bundled
  walks. `Resource` carries display name + description, thumbnail
  paths, RTT entity ref, `refined_version` (the raw→refined edge),
  `validate_default_cargo_box`, `density: Option<Density>`, and
  `volatility: Option<Volatility>`. SC 4.8: 206 records, 30 refining
  edges, 205 resolve names, 206/206 carry density with physically
  grounded values (Tungsten Ore = 19,300 kg/m³ ≈ real Tungsten).
  Plus the shared `CargoQuantity` primitive (Standard/Centi/Micro
  variants with `.to_scu()` normalization) and `DensityUnit`
  (GramsPerCm3 with `.to_kg_per_m3()`).

- **`sc-crafting` future-proofing pass — full recipe surface.** Owns
  the whole `libs/foundry/records/crafting/` subsystem (minus the
  legacy salvage/repair recipes). 8 typed surfaces, every polymorphic
  enum carries an `Other { type_name, struct_index }` fallback for
  dormant variants so future regen-after-population promotes them
  cleanly. Live-validated end-to-end against SC 4.8 LIVE.
  - **`Blueprints`** index + `Blueprint { category, process, tiers }`
    with by_record_guid / by_category / by_crafted_entity reverse
    lookups. `Process { Creation { entity_class } | Other }`. Tier
    carries `recipe: Option<Recipe>` + `research: Option<Research>`.
    Sample: P4-AR Rifle resolves to 150s craft time + Aluminum 0.04
    SCU + Hephaestanite 0.02 SCU + Iron 0.02 SCU.
  - **`Duration { days, hours, minutes, seconds }`** projected from
    `TimeValue_Partitioned` (the only populated `TimeValue_*` in 4.8).
  - **`Recipe { craft_time, costs, results, is_shared }`** with
    `RecipeCosts { mandatory, optional }` and the recursive
    `Cost { Resource(ResourceCost) | Item(ItemCost) | Select { count,
    options } | Other }` tree. SC 4.8 universally shapes mandatory
    as `Select(Select(Resource))`.
  - **`ResourceCost { resource: Guid, quantity: Option<CargoQuantity>,
    min_quality }`** and `ItemCost { entity_class, quantity, min_quality }`.
  - **`RecipeResult { Item | Resource | Other }`** — Vec preserved
    even though SC 4.8 results are universally empty (Creation's
    `entity_class` IS the output).
  - **`Research { unlock, costs }`** + `ResearchUnlock { Default |
    Other }`. Present-but-empty on 57% of tiers.
  - **`Categories`** — 20 marker-record categories (FPSWeapons /
    FPSArmours / VehicleWeaponsS1-6 / Medical / Refining/Dismantle
    Examples / …) + database_guid, built from `RecordPaths`.
  - **`GlobalParams`** singleton — refining_quality_unit_multiplier,
    default_composition_quality, dismantle blacklists, and
    `default_blueprint_whitelist` (the 9 default-unlocked blueprints
    at character start: basic dismantle, P4-AR, behr_pistol, light
    combat armor parts, ammo magazines).
  - **`GameplayProperties`** (29 records) — `GameplayProperty {
    property_name_key, unit_format_key, display_transformation,
    name_overrides }` with `DisplayTransformation { Scale { factor }
    | ConvertFactorToPercentChange | ConvertFactorToNegatedPercentChange
    | ConvertValueToFactorOfBaseValue | Sequence(Vec<Self>) | Other }`
    (recursive). `PropertyNameOverride` with `OverrideCondition::ItemType
    { match_item_types: Vec<EItemType>, match_sub_types: Vec<EItemSubType> }`
    via the enum_serde DCB-string adapter pattern.
  - **`Quality`** — standalone records under `qualitydistribution/`,
    `qualitylocationoverride/`, `qualityquantization/`. 10 / 12 / 38
    in SC 4.8. `QualityDistributionShape::Normal { min, max, mean,
    stddev }`, `LocationOverrideEntry { location, distribution:
    Option<DistributionRef> }` where `DistributionRef { Inline |
    Record(Guid) | Other }` captures both inline and shared-by-RecordRef
    forms, and `QuantizationBand { start, end, mapped_value }` maps
    quality ranges to discrete outputs. Per-resource quality data
    (also reachable via `ResourceType.properties` → `ResourceTypeCraftingData`)
    has been confirmed independent of the standalone records (134/134
    location-override entries inline, 0 RecordRef cross-links).
  - **`cargo_quantity_from_ptr`** projection helper. Lives here, not
    sc-resources, because the Centi/Micro pool types are gated under
    the `crafting` feature.
  - **`BlueprintsBuilder`** implementing `RecordVisitor` for bundled
    walks (interest = `["CraftingBlueprintRecord"]`).

- **Umbrella `sc-holotable` integration.** New `resources` feature,
  `resources` module re-exporting `sc_resources::*`. `crafting` now
  depends on `resources` transitively. Prelude grows the full
  sc-resources + sc-crafting type surface.

### Changed

- **`Foundations` grows a `resources: Resources` field.**
  `build_foundations` is now a 5-builder bundled `all_records` pass
  (was 4). `RecordPaths` still declares `AllRecords` so the walk shape
  doesn't change — Resources rides along for free.

- **`HolotableSnapshot` grows `resources: Option<Resources>`** and
  bumps `HOLOTABLE_COOK_VERSION` from 1 to 2. Old snapshots fall back
  per the `ProcessedSnapshot` version-guard machinery
  (rebuild from raw / live).

### Removed (breaking)

- **`sc_crafting::BlueprintItem`** and the free functions
  **`sc_crafting::all_blueprints` / `sc_crafting::resolve_blueprint`**.
  Use [`Blueprints::build`] + [`Blueprints::get`] + [`Blueprints::iter`]
  instead — the new types carry everything the old shims did, plus the
  full recipe surface. `sc-missions` re-exports of the same names also
  dropped; `sc_missions::BlueprintPoolEntry.blueprint` is now a
  `sc_crafting::Blueprint`.

### Fixed

- `holotable_snapshot_round_trip` test built `HolotableSnapshot`
  without its `items` field — was masked because workspace
  `cargo check --all-targets` runs with the umbrella's empty default
  features, so the test target never compiled.

## [v0.8.0] - 2026-05-29

### Changed (breaking)

- **Uniform API shape: domain-noun cooked indexes** (new rules 6–7 in
  `docs/workspace-structure.md`). Each data crate exposes one primary type
  named for its domain, built with `Type::build`, shape via methods, grouping
  folded in as a field. Renames: `ItemCache`→`Items`, `TagTree`→`Tags`,
  `ManufacturerRegistry`→`Manufacturers`, `MissionIndex`→`Missions`, and the
  sc-missions sub-types `ShipRegistry`/`LocationRegistry`/`LocalityRegistry`/
  `RewardCurrencyCatalog`/`BlueprintPoolRegistry` →
  `Ships`/`Locations`/`Localities`/`RewardCurrencies`/`BlueprintPools`. Each
  index also exposes a `{Type}Builder` for bundled walks.
- **Foundational builders take `&RecordStore`** (narrowest sufficient input):
  `Items`/`Tags`/`Manufacturers::build(&RecordStore)`. Builders needing the raw
  db (`RecordPaths`) or asset data keep `&Datacore`; dependency indices are
  appended by reference.
- **`sc-weapons`: `build_weapon_pools` (tuple) → `Weapons`** —
  `Weapons { ships, fps, missiles, pools }` via `Weapons::build(&Datacore,
  &Items)`. `WeaponPools` is now the `pools` field; `iter_*` remain for
  streaming.
- **Crate rename `sc-contracts` → `sc-missions`.**
- **Crate rename `sc-installs` → `sc-discovery`** — the `install` substring
  tripped Windows installer-detection (UAC), blocking the test binary from
  launching. The crate discovers/locates the install; it doesn't install.

### Removed

- **`DatacoreConfig`** — dissolved; cooked indices are explicit `X::build`
  calls in their owning crates.
- **`DatacoreSnapshot`, `Datacore::snapshot()`, `Datacore::into_snapshot()`** —
  `Datacore` owns a `RecordStore` directly; use `Datacore::records()`.

### Added

- **`RecordPaths`** (sc-extract) — every record's file path/name/type by GUID
  plus a `/`-segment trie (`get`/`at`/`under`/`children`/`roots`). The DCB path
  is a classification axis (e.g. manufacturer kind).
- **Bundled-walk API** (sc-extract) — `RecordVisitor`/`Interest`/`VisitItem`/
  `BundledWalk` + tuple `VisitorSet`. Build several indices in one
  `all_records` pass; `X::build` stays as the single-index path.
- **Generic `ProcessedSnapshot<T>`** (sc-extract) — serialize a cooked index
  (zstd + msgpack, envelope + cook-schema version guard) for sub-second load
  vs the raw snapshot's full re-parse. All four cooked indices are
  serde-capable (`LocaleKey` gains serde; the generated `EItemType`/
  `EItemSubType` round-trip as DCB strings via a new generator-emitted
  `as_dcb_str`).
- **`sc-holotable` umbrella crate** — feature-gated re-exports + `prelude`,
  `build_foundations` (one bundled pass over all foundational indices), and
  `HolotableSnapshot` (a serializable bundle of the cooked indices). The
  recommended public dependency.

## [v0.7.0] - 2026-05-28

### Added

- **`sc-extract`: item classification on `LocalizedItem` / `LocalizedItemCache`.**
  The per-entity cache now also captures the raw `AttachDef.Type` and
  `AttachDef.SubType` strings (e.g. `"Char_Armor_Helmet"`, `"WeaponPersonal"`)
  alongside the existing locale keys — they come from the same
  `SAttachableComponentParams.AttachDef` (`SItemDefinition`) walk, so no extra
  pass. New `LocalizedItem.item_type` / `.item_sub_type` fields and
  `LocalizedItemCache::item_type(guid)` / `::item_sub_type(guid)` accessors.
  Values are the DCB enum-value names verbatim, leaving category mapping to
  consumers. Hearth uses this to group its blueprint catalog by item type.
- The localization walk now tolerates a missing `Localization` block: an
  entity with a `Type` but no localized name is still cached (previously it
  was skipped entirely). Existing name-resolution behaviour is unchanged for
  entities that do have `Localization`.

## [v0.6.0] - 2026-05-28

### Added

- **`sc-discovery`: `Installation::platform_id: Option<String>`.** Authoritative
  `'prod'` / `'ptu'` tag from the launcher store, populated during
  `discover()` and `discover_default()`. Lets consumers route to the right
  services endpoint or scope personal state by environment without re-mapping
  from `Channel`. `None` when discovery fell back to log parsing (the log
  doesn't carry this field) or when the install was constructed via
  `Installation::from_root` / `from_parts`. Hearth uses this to keep
  PTU progress out of PU tables; downstream consumers may find it useful
  for any prod-vs-test split. Already exposed on the lower-level
  `StoreInstall`; this just plumbs it to the public `Installation`.

- **`sc-discovery`: `read_identity()` / `read_identity_from()`.** Opt-in API
  exposing the currently-logged-in RSI handle from the launcher store's
  `identity` block. New type: `LauncherIdentity { handle: String }`.
  Only the handle is exposed — other identity fields (email, Heap account
  ID, tracking UUIDs) are either PII or already derivable elsewhere, and
  stay internal. New error variant `Error::LauncherIdentityMissing`
  covers the "store decrypted but no nickname" case; callers can fall
  back to log parsing (`Handle[…]` in `<Legacy login response>` lines).
  Consumers should treat the value as a single-point-in-time snapshot:
  switching RSI accounts in the launcher overwrites it, so multi-account
  discovery is fundamentally log-based.

## [v0.5.0] - 2026-05-26

### Changed (breaking)

- **`sc-missions`: `MissionRewards.blueprint: Option<BlueprintReward>` → `blueprints: Vec<BlueprintReward>`.**
  Multi-pool missions in the DCB store multiple `BlueprintRewards`
  entries side-by-side in their `contractResults`; the old `Option`
  shape combined with an early `return` in `resolve_blueprint_reward`
  silently dropped every pool past the first. The new `Vec` shape
  preserves all entries. Field rename is intentional — every
  consumer's call site breaks at compile time, making the migration
  auditable rather than a silent semantic shift.
- **`sc-missions`: `BlueprintReward` slimmed to `{ chance, pool_guid }`.**
  Dropped the duplicated `pool_name` and cloned `items: Vec<BlueprintItem>`
  that previously lived on each reward. Consumers resolve the pool's
  name and items via [`BlueprintPools::get(pool_guid)`] at
  render time. Single source of truth for pool contents; no more
  silent drift between the registry and the mission's snapshot.
- **`sc-missions`: `expand_all` no longer takes `&BlueprintPools`.**
  Now that `materialise_blueprint` doesn't need to resolve items at
  build time, the param is dropped from the entire `expand_all` /
  `walk_handler` / `emit_*` / `build_expansion` chain. `Missions::build`
  populates the reverse index after expansion via the new
  `link_missions` call.

### Added

- **`sc-missions`: reverse-index lookups on `BlueprintPools`.**
  New methods unlock pool → missions and item → missions queries:
  - `missions_for_pool(pool_guid) -> &[Guid]` — mission GUIDs that
    award the given blueprint pool. Populated by `Missions::build`
    via the new `link_missions(&[Mission])` after `expand_all`.
  - `pools_containing_item(blueprint_record_guid) -> Vec<&BlueprintPool>` —
    every pool that contains the given blueprint record as one of
    its items.
  - `missions_for_item(blueprint_record_guid) -> Vec<Guid>` —
    convenience composition of the above two, dedup'd. Powers
    consumer queries like "missions that drop blueprint X" and
    "missions that drop blueprints I don't own yet" (the cross-
    domain query [`bulkhead`](https://github.com/VeeLume/bulkhead)
    needs once an inventory tracker lands).
- **`sc-extract`: `strip_locale_metadata` helper + universal normalization
  at parse / set time.** CIG ships some entries with a `,P` metadata
  suffix (probably *plural* or *pronoun-aware*) on weapon variant
  names — observed on ~12,873 entries in the SC 4.8 LIVE locale:
  ```
  item_Nameutfl_crossbow_ballistic_01_tint01,P=Novian "Nighthunter" Crossbow
  ```
  DCB references use the bare key, so the suffix silently broke
  lookup for every affected variant. Now stripped at every locale
  construction point: `LocaleMap::parse`, `LocaleMap::parse_utf8_bom`,
  `LocaleMap::set`. New `pub fn strip_locale_metadata(&str) -> &str`
  exposed for downstream consumers (e.g. sc-langpatch's INI parsers)
  so the same normalization can apply at their boundaries too.
- **`sc-missions`: `blueprint_item_probe` example.** Dumps every
  `BlueprintItem` in a matching mission's blueprint pools with full
  DCB metadata — record names, entity record + struct type,
  `LocalizedItemCache` entries, every component on the crafted entity
  + any `Localization` blocks they carry. Diagnostic tool for
  investigating display-name resolution gaps. Built during the locale
  `,P` investigation and kept around for future digging.

### Fixed

- **`sc-missions`: `blueprint_pool_consistent` switched to per-set
  equality.** With `MissionRewards.blueprints` now a `Vec`, the
  old "all members agree on one pool guid" check needs to compare
  the *set* of pool guids across members. Members A {X, Y} and B {X, Y}
  are consistent; A {X, Y} and C {X, Z} are not.

### Internal

- `cargo fmt` pass across `crates/sc-missions/src/axes.rs` and
  ~8 example files. Pure whitespace reflow, no semantic change.

## [v0.4.0] - 2026-05-24

### Added

- **`sc-missions`: tag-axis classifier.** New `axes` module exposes
  `AxisKind`, `AxisValues`, `AxisDiff`, `SharedTag`. Classifies tags
  by their position in the `Tags` (`AI/Ship/CombatClass/*`,
  `AI/SkillDefinitions/*`, `Missions/VehicleType/Ship/*`,
  `Ship/Model/*`, `EntityEffectSystem/Tags/*`, etc.) into a small
  set of player-meaningful families. Renderers use this to decide
  which axes to collapse silently (skill, combat-class agreement)
  vs surface as per-alternative variance (hull, ship class, effects
  like Distortion).

- **`Mission::combat_class()` / `Mission::ship_count_range()`.**
  `combat_class` returns the CombatClass tag shared by every ship-spawn
  alternative across the mission (e.g. `"VeryEasy"`), or `None` when
  groups disagree or have no CombatClass tag. `ship_count_range`
  returns the `(min, max)` total ship count summed across all
  ship/entity slot groups — honest min from picking the smallest
  alternative in each group, honest max from the largest.

### Changed (breaking)

- **`sc-missions`: `EncounterPhase` reshaped to preserve
  `ShipOptions` alternatives.** Old shape `EncounterPhase { name,
  slots: Vec<S> }` flattened the three-level DCB nesting
  (`ShipGroup → ShipOptions → Ship`) and lost the boundary between
  "concurrent slot groups" (all fire) and "weighted alternatives
  inside one group" (engine picks one). New shape:
  `EncounterPhase { name, groups: Vec<SlotGroup<S>> }`, with
  `SlotGroup { options, concurrent_range, weight_uniform, axes,
  shared_tags }`. Each `SlotGroup` corresponds to one
  `SpawnDescription_ShipOptions` and carries pre-computed
  `AxisDiff` + `shared_tags` (with cached `AxisKind`) so consumers
  don't have to re-walk the tag tree.
  - Fixes ~14% of ship-spawn `MissionProperty` displays that were
    over-counting by summing concurrent across alternatives (the
    "Settle a Score shows 6× Scythe instead of 1-3" pattern). See
    the investigation thread in chat history for the full census.
  - **Migration:** read access patterns like `phase.slots.iter()` /
    `phase.slots.len()` become `phase.all_options()` /
    `phase.option_count()` for "flatten everything" consumers, or
    `phase.groups.iter().flat_map(|g| g.options.iter())` for
    consumers that want the explicit grouping. Renderers should
    iterate `phase.groups` directly to respect the alternatives
    boundary.

## [v0.3.0] - 2026-05-03

### Added

- **`sc-discovery`: launcher-store discovery.** New module `launcher_store`
  reads `%APPDATA%/rsilauncher/launcher store.json` (electron-store /
  AES-256-CBC) for an authoritative list of installed channels — works
  even for channels never launched. Encryption key is extracted at
  runtime from the launcher's own `app.asar` (no embedded secret).
  - New `discover_default()` returns the channel from the launcher's
    `library.defaults[]` — better "default install" UX than
    `discover_primary` (hardcoded LIVE-first).
  - `discover()` and `discover_primary()` now go through the store
    first, fall back to log parsing on any failure.
  - New types: `StoreInstall`, `StoreSnapshot`. New free functions:
    `read_launcher_store`, `read_launcher_snapshot`, plus `_from`
    siblings.
  - New deps: `aes`, `cbc`, `pbkdf2`, `sha2` (pure-rust, no DPAPI).
  - See `docs/launcher-store.md` for the full launcher-store reference.

- **`sc-discovery`: broader log parsing.** Recognises `[Installer]` and
  `Deleting <root>\loginData.json` markers in addition to
  `[Launcher::launch]`, so log-fallback discovery finds channels that
  have been installed but never launched. New `LogEntry` /
  `LogEntryKind` types; `parse_launcher_log_entries` returns
  `Vec<LogEntry>`.

- **`Channel::install_dir_name()`** — on-disk directory name for a
  channel (notably `TECH-PREVIEW`, distinct from the display name `TECH`).

### Changed (breaking)

- **`sc-discovery`: `Installation::launcher_version_string()` removed.**
  Replaced with two explicit alternatives because the old auto-derivation
  was silently off-by-patch-number once any hotfix shipped on top of an
  X.Y.0 branch (the manifest's `Branch` field doesn't roll forward):
  - `Installation::launcher_version_label: Option<String>` (new public
    field) — authoritative store-provided label, e.g.
    `"4.7.2-live.11715810"`. Set by store-using discovery paths; `None`
    when discovery fell back to log parsing.
  - `Installation::launcher_version_string_derived()` (renamed) —
    locally derived from manifest fields; carries an explicit staleness
    caveat. Consumers that want fallback semantics must opt in
    explicitly.

  `sc-generator` now uses `launcher_version_label` exclusively and
  refuses to fall back to derivation, so a wrong tag like
  `datacore/4.7.0-live.X` for a 4.7.2 build can't slip through. The
  regen script gets this for free.

- **`sc-discovery`: `Error::NoLaunchEntries` renamed** to
  `Error::NoInstallEntries` — the error now also covers logs that have
  no `Installer` markers, not just no launch markers.

- **`sc-discovery`: `parse_launcher_log_entries` return type changed**
  from `Vec<(Channel, PathBuf)>` to `Vec<LogEntry>`.

- **`sc-discovery`: legacy plain-text manifest parsing removed.** Only
  the v2 nested `{"Data": {...}}` shape is parsed now. The legacy
  flat-format support was code path debt — every shipped Star Citizen
  build the workspace targets uses the v2 shape.

## [v0.2.0] - 2026-05-02

### Changed (breaking)

- **`sc-missions` v2 redesign — Mission-centric API.** Wholesale
  rename and reshape of the public surface; every consumer needs
  updates. Design doc: `docs/sc-missions-v2.md`; consumer guide:
  `docs/sc-missions-guide.md`.
  - `Contract` → `Mission`, `ContractIndex` → `Missions`,
    `EncounterWave` → `EncounterPhase` (now generic
    `EncounterPhase<S>`).
  - `MissionOrigin` consolidates the previously-flat handler fields
    (`MissionContractHandler` / `RandomMissionParams` / variation
    metadata) into one enum.
  - `MissionRewards` collapses six previously-flat reward fields
    (UEC, REC, reputation, …) into one struct.
  - `EncounterSlot` carries symmetric `TagBag`s (positive / negative
    / markup / entity) instead of the v1 ad-hoc tag plumbing.
  - `Encounter` enum replaces v1's ship-only encounter type. Variants
    `Ships` / `Npcs` / `Entities` / `Unknown` widen NPC and entity
    coverage; NPC slots expose `mission_allied_marker` (48 slots on
    SC 4.7), `is_critical`, `faction_override`.
  - Implicit BP merge step removed; `Variation`, `title_siblings`,
    and `find_bp_conflicts` deleted. Consumers walking the
    inheritance chain manually should switch to `Missions` /
    `MissionPools`.

### Added

- **`MissionPools`** precomputed on the index, with opt-in
  divergence helpers for consumers that need to reason about per-BP
  pool drift without re-walking the graph themselves.
- **`Ships::resolve_spawn`** — tag-tree subsumption + spawn-
  state filter. Recovered 80 of 335 previously-empty ship-encounter
  slots on SC 4.7 LIVE (24% drop). Three coupled bugs fixed: ancestor
  tag matching, `AI > Ship > SpawnFlags` / `AI > CargoManifest` state
  tags being misread as identity filters, and the dual-`Ship`-node
  intent gate over-firing. See `status.md` "Last worked on" for the
  data-driven derivation.
- **Narrow-consumer re-exports** on `sc-missions` and `sc-weapons`
  (`EntityClassDefinition`, locale-key cluster API) so callers don't
  have to depend on `sc-extract` directly for common types.
- **`tools/sc-explorer`** — interactive TUI binary with three tabs
  (Pools / Contracts / Weapons). Per-crate `tui` modules
  (`sc-missions/src/tui`, `sc-weapons/src/tui`) own their domain
  views behind a `tui` feature.
- **Investigation examples** (committed under
  `crates/sc-missions/examples/`) — `contract_dump`, `ambush_dig`,
  `damage_dig`, `salvage_pool`, `spawn_dig`, `encounter_analytics`,
  `encounter_kinds`, `role_investigation`, `tier_investigation`.
  Canonical way to run a quick dig against a fresh DCB regen.

### Fixed

- `EncounterSlot` now forwards typed signals on ship-spawn entries
  (previously dropped during extraction).
- TUI encounter-detail view surfaces the forwarded typed signals.

## [v0.1.0] - 2026-04-25

### Added

- `sc_missions::Contract` and `sc_missions::Variation` now carry
  `title_key: Option<LocaleKey>` and `description_key: Option<LocaleKey>`
  alongside the resolved `title` / `description` strings. Consumers
  patching `global.ini` (sc-langpatch, translation-extraction tooling)
  no longer need to re-walk the contract inheritance chain to recover
  the raw INI key the displayed text was resolved from.
- `sc_missions::ResolvedText` gained the same `title_key` /
  `description_key` fields; `resolve_contract_text` fills them during
  the existing inheritance walk at no extra cost.
- `sc_missions::ExpandedContract` propagates the keys so
  pre-merge consumers see them too.

### Changed

- `ResolvedText` is still constructible via field-init but now requires
  four fields instead of two. Call sites that built it manually should
  use `..Default::default()` to stay forward-compatible.
