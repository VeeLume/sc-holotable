//! The picture of a whole planet or moon.

use sc_extract::{AssetSource, Error, Material, Result, Texture};
use sc_locations::{Location, LocationKind};

use crate::trig::map_coordinates;
use crate::vector::unit;

/// Texture slot of the picture in a star map material.
const PICTURE_SLOT: &str = "TexSlot4";
/// The picture begins this much of a turn east of +X.
const TURN: f64 = 0.25;

/// What a planet or moon looks like from far away: the picture the game's own
/// star map wraps around it, 4096 x 2048 on LIVE 5.0.
///
/// Every planet and moon has one, also those without ground to read. On some
/// (Hurston, Pyro I, Pyro IV) clouds seem to be painted in. For a view from
/// nearby take [`GroundType::color`](crate::GroundType::color), which knows
/// the ground to a few metres.
///
/// ```no_run
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// # let assets = sc_extract::AssetSource::from_install(&sc_discovery::discover_primary()?)?;
/// # let (locations, body): (sc_locations::Locations, sc_locations::Body) = todo!();
/// use sc_extract::RecordCollection;
/// use sc_surface::Picture;
///
/// if let Some(location) = locations.get(&body.guid)
///     && let Some(picture) = Picture::read(&assets, location)?
/// {
///     let [across, down] = Picture::uv([1.0, 0.0, 0.0]);
///     println!("{} wide, 0 N 0 E at {across}, {down}", picture.texture.width());
/// }
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone)]
pub struct Picture {
    /// sRGB colour, block compressed.
    pub texture: Texture,
}

impl Picture {
    /// `None` when the location is not a planet or moon, or names no picture.
    pub fn read(assets: &AssetSource, location: &Location) -> Result<Option<Self>> {
        if !matches!(location.kind, LocationKind::Planet | LocationKind::Moon) {
            return Ok(None);
        }
        let Some(path) = &location.star_map_material else {
            return Ok(None);
        };
        let material = Material::read(assets, path)?;
        let file = (material.submaterials.iter())
            .find_map(|m| m.texture(PICTURE_SLOT))
            .ok_or_else(|| Error::Texture(format!("{path} has no {PICTURE_SLOT}")))?;
        let texture = Texture::read(assets, &file.file)?;
        Ok(Some(Self { texture }))
    }

    /// Where a position in the body's frame lies in the picture: across from
    /// its left edge, which wraps, and down from its top, both 0..1.
    ///
    /// Compared with the terrain on the 26 bodies that have any. Crusader,
    /// ArcCorp, Pyro V, Nyx II and Nyx III have none, so there it is assumed.
    pub fn uv(position: [f64; 3]) -> [f64; 2] {
        let [east, down] = map_coordinates(unit(position));
        [(east - TURN).rem_euclid(1.0), down]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_begins_a_quarter_turn_east() {
        let close = |a: [f64; 2], b: [f64; 2]| (0..2).all(|i| (a[i] - b[i]).abs() < 1e-4);
        let [across, _] = Picture::uv([0.0, 5.0, 0.0]);
        assert!(!(1e-4..0.9999).contains(&across), "the edge: {across}");
        assert!(close(Picture::uv([-5.0, 0.0, 0.0]), [0.25, 0.5]));
        assert!(close(Picture::uv([5.0, 0.0, 0.0]), [0.75, 0.5]));
        assert!(Picture::uv([0.0, 0.0, 1.0])[1] < 1e-4, "north is up");
    }
}
