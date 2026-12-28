//! The ground of planets and moons: how high it is at any point, what kind
//! and colour it is, where the sea stands, the rocks and plants on it down to
//! grass and pebbles, and the points that can carry a deposit; the [`Picture`] of a whole body; its
//! [`Air`], with the dust in it, and its [`AirDensity`]; and what gives all of it the colours the
//! game shows: the [`Sun`] and the [`ColorFilter`].
//!
//! A [`Surface`] is one body's terrain, read from the archive and computed as
//! the client computes it. Everything is in the body's own frame, the one
//! places on a body are given in: metres from its centre, +Z north.
//!
//! ```no_run
//! use sc_extract::{AssetConfig, AssetData, AssetSource, Datacore, RecordCollection};
//! use sc_locations::{Bodies, Locations};
//! use sc_surface::{Ecosystems, Surface};
//!
//! let install = sc_discovery::discover_primary()?;
//! let assets = AssetSource::from_install(&install)?;
//! let data = AssetData::extract(&assets, &AssetConfig::standard())?;
//! let datacore = Datacore::parse(&assets, &data)?;
//! let bodies = Bodies::build(&assets, &Locations::build(datacore.records()))?;
//! let ecosystems = Ecosystems::build(&assets)?;
//! for body in bodies.values() {
//!     match Surface::read(&assets, &ecosystems, body)? {
//!         Some(ground) => println!("{}: {:.1} m at 0 N 0 E", body.short_id(), ground.height([1.0, 0.0, 0.0])),
//!         None => println!("{} has no terrain", body.short_id()),
//!     }
//! }
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! # Where it comes from
//!
//! - `<body>.ale` in the body's container: chunk `0x11` is one JSON document
//!   with the radius, the height scale, a grid that names the ecosystem of
//!   every cell, and a second grid that shifts each cell's tiling.
//! - The global height map, 16 bit: texture slot 8 of the terrain material
//!   the document names. (The `_displ.r16` beside it is a stale leftover on
//!   Nyx I.)
//! - One repeating relief map per ecosystem, named by the `.eco` files
//!   ([`Ecosystems`]).
//! - The kind of ground and its colour: humidity and temperature, from
//!   texture slot 4 of the material and a repeating map per ecosystem, looked
//!   up in the document's tables ([`Surface::ground_type`]).
//! - The texture close up: another table of the document gives its place in
//!   the list the terrain material names ([`Surface::ground_textures`]).
//! - The air: the document's atmosphere and ground fog ([`Air::read`]).
//! - How dense it is: the state its entity names, a DataCore record
//!   ([`AirDensity`]).
//! - The colour of sunlight: an entity in the star's container ([`Suns`]).
//! - The colour filters: entities in the body's container
//!   ([`ColorFilters`]).
//! - The points that can carry a deposit, and those of rocks and plants: a
//!   fixed pattern laid over cells of about 600 m ([`Surface::ore_points`],
//!   [`Surface::objects`]).
//! - The points of grass, pebbles and other ground cover: a grid of some 3.8 m
//!   in square patches, whose size the document gives
//!   ([`Surface::ground_cover`]).
//! - What places do to the ground around them: the containers a body nests list
//!   what levels it, what keeps it clear and what opens a hole in it
//!   ([`Surface::holes`]).
//! - What stands at a point: the `.opr` files ([`ObjectPresets`]), of which the
//!   same climate picks one.
//!
//! # How good it is (LIVE 5.0)
//!
//! Within 3 cm of the height the client itself prints, at 14 points over Pyro
//! VI and 6 over Pyro II. That is the ground before places level it
//! ([`Surface::bare_height`]), on which the origins of places stand as well,
//! within centimetres on the planets and moons of Stanton and Pyro. The
//! levelled ground was not measured in the game, but the parts of places fit
//! it: thousands of them, down to heaps of sand, lie within centimetres of it
//! and metres off the bare ground. Nyx I, built with the game's newer planet
//! format, is less exact before levelling: its nine places are up to 1.5 m
//! off.
//!
//! Averaged over a body, the ground's colours are those of the game's star map
//! picture on 16 of 25 bodies. The other pictures are brighter, Hurston's and
//! Pyro IV's probably with clouds. Nyx I's ground colour is not known.
//!
//! The texture close up is the one in photographs at 18 spots of one place on
//! Pyro II, down to a patch a metre wide, and on one of them its cracks lie
//! within 10 cm of where [`Surface::texture_uv`] puts them. In the light of
//! Pyro's sun its colours are within 5 of 255 of three of the photographs,
//! once the exposure is set; in white light they are 20 off. The filter
//! there is one that changes nothing; the others, and the air by itself, were
//! not compared with the game.
//!
//! The kind of ground fits what grows in photographs at 11 of 13 spots, all in
//! one place on Pyro VI. Ore points are checked at four deposits on
//! Pyro II.
//!
//! Rocks and plants were compared with photographs of one place on Pyro VI
//! only: the ones measured on two photos stand where the game draws them, with
//! the same model, size and turn. One in thirty points or so may still pick
//! another preset, where the climate is right at the border of two: moving a
//! point by 30 cm does that.
//!
//! Ground cover was compared with photographs of one place each on Pyro II and
//! Pyro VI: every dead shrub, patch of stones and patch of broken coral near
//! the camera is where it is calculated, two shrubs within half a metre. Many
//! of the stones do not show in the photographs. They are up to a few
//! centimetres thick and probably sunk in the bumps the game draws on the
//! ground, which [`Surface::height`] leaves out.
//!
//! Not read: clouds, rivers, and four changes to the ground of microTech that its own
//! document lists. Rocks and buildings are not part of the height.

mod air;
mod air_density;
mod cell;
mod climate;
mod color_filter;
mod cover;
mod ecosystem;
mod entity;
mod ground_cover;
mod map;
mod object_preset;
mod ore;
mod pattern;
mod picture;
mod planet;
mod scatter;
mod site;
mod sun;
mod surface;
mod trig;
mod vector;

pub use air::{Absorption, Air, FogClearing, FogLayer, GroundFog, Haze};
pub use air_density::AirDensity;
pub use color_filter::{ColorFilter, ColorFilters};
pub use cover::{GroundTexture, GroundType};
pub use ecosystem::{Ecosystem, Ecosystems};
pub use ground_cover::GroundCover;
pub use object_preset::{
    GroundCoverRecipe, ObjectGroup, ObjectPreset, ObjectPresets, ObjectRecipe,
};
pub use ore::OrePoint;
pub use picture::Picture;
/// Re-export the canonical accessor trait so consumers can bring the
/// `get` / `iter` / `len` / `values` surface into scope alongside the collections.
pub use sc_extract::RecordCollection;
pub use scatter::SurfaceObject;
pub use site::GroundBox;
pub use sun::{Sun, Suns};
pub use surface::{Sea, Surface};
