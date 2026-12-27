//! The ground of planets and moons: how high it is at any point, what kind it
//! and colour it is, where the sea stands, and the points that can carry a
//! deposit; and the [`Picture`] of a whole body.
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
//! - The kind of ground and its colour: humidity and temperature, from texture slot 4 of the
//!   material and a repeating map per ecosystem, looked up in the document's
//!   tables ([`Surface::ground_type`]).
//! - The points that can carry a deposit: a fixed pattern laid over cells of
//!   about 600 m ([`Surface::ore_points`]).
//!
//! # How good it is (LIVE 5.0)
//!
//! Within 3 cm of the height the client itself prints, at 14 points over Pyro
//! VI and 6 over Pyro II. Outposts on the planets and moons of Stanton and Pyro
//! stand within centimetres of it. Nyx I, built with the game's newer planet
//! format, is less exact: its nine places are up to 1.5 m off.
//!
//! Averaged over a body, the ground's colours are those of the game's star map
//! picture on 16 of 25 bodies. The other pictures are brighter, Hurston's and
//! Pyro IV's probably with clouds. Nyx I's ground colour is not known.
//!
//! The kind of ground fits what grows in photographs at 11 of 13 spots, all in
//! one place on Pyro VI. Ore points are checked at four deposits on
//! Pyro II.
//!
//! Not read: rivers, holes and other local changes to the terrain (`areas`
//! and `geometryModifiers` in the document). A cave mouth or a levelled
//! building site can differ. Rocks and buildings are not part of the ground.

mod climate;
mod cover;
mod ecosystem;
mod map;
mod object_preset;
mod ore;
mod pattern;
mod picture;
mod planet;
mod surface;
mod trig;
mod vector;

pub use cover::GroundType;
pub use ecosystem::{Ecosystem, Ecosystems};
pub use object_preset::{ObjectPreset, ObjectPresets};
pub use ore::OrePoint;
pub use picture::Picture;
/// Re-export the canonical accessor trait so consumers can bring the
/// `get` / `iter` / `len` / `values` surface into scope alongside the collections.
pub use sc_extract::RecordCollection;
pub use surface::{Sea, Surface};
