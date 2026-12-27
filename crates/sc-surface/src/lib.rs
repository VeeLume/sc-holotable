//! The ground of planets and moons: how high it is at any point.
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
//!
//! # How good it is (LIVE 5.0)
//!
//! Within 2 cm of the height the client itself prints, at 14 points of a
//! flight over Pyro VI. Outposts on the planets and moons of Stanton and Pyro
//! stand within centimetres of it. Nyx I, built with the game's newer planet
//! format, is less exact: its nine places are up to 1.5 m off.
//!
//! Not read: rivers, holes and other local changes to the terrain (`areas`
//! and `geometryModifiers` in the document). A cave mouth or a levelled
//! building site can differ. Rocks and buildings are not part of the ground.

mod ecosystem;
mod map;
mod planet;
mod surface;
mod trig;

pub use ecosystem::{Ecosystem, Ecosystems};
/// Re-export the canonical accessor trait so consumers can bring the
/// `get` / `iter` / `len` / `values` surface into scope alongside the collections.
pub use sc_extract::RecordCollection;
pub use surface::Surface;
