//! Where a pilot's eye sits, from data alone ([`Pilot::eye`]): the seat's
//! actor bone in its seated pose, plus the character's `HeadCam` bone in
//! the seat's flying idle. The chain is in the `sc_vehicles::Pilot` docs.
//!
//! LIVE 4.10, female character, against `r_DisplayInfo` (data − measured,
//! forward / up, pull applied, FOV 60 then forward at 84): GAMA Hyun
//! (HOTAS C/L) +2.2 / +0.1 cm, +1.8 cm (the male skeleton's eye sits 6 cm
//! higher; the measured height is the female's to the mm), DRAK Golem
//! (dual stick; its idle keys `HeadCam` itself, so both skeletons agree)
//! +2.6 / −0.7 cm, +2.2 cm, ARGO MOTH pilot +1.9 / −0.7 cm, +2.5 cm, RSI
//! Constellation Mk5 pilot (HOTAS R/L) +5.1 / +2.6 cm. The pull accounts
//! for the measured 1–2 cm forward move from FOV 60 to 84 (`r_DisplayInfo`
//! rounds to 1 cm). Open: ~2.2 cm forward left on three seats, and the
//! Constellation. Turret seats (`ctrl_Turret_standard`) route through tagged
//! fragments this does not follow. The idle loops move `HeadCam` by at most
//! ±1.5 mm (the sway column).
//!
//! Head stabilisation adds no offset at rest (LIVE 4.10 executable). Each
//! seat idle's `EyeStabilization1P` 0.5 and the default head weight 1.0
//! (`HeadStabilization1P` only on enter/exit fragments) feed CryAnimation's
//! first-person aim adjust (`DirectionalIK_Definition`: `HeadCam`, four neck
//! and four spine joints). Eye stabilisation only rotates `HeadCam` (roll
//! out). The neck and spine rotate by the angle between the camera's +Y and
//! its target, ~0 with the view along the seat's sit frame. The
//! `Head_LowPass` channel and the G-stress offset on it go through a
//! critically damped follow that settles on the animated value.
//!
//! ```bash
//! cargo run -p sc-vehicles --release --example hud_eye_probe [-- SHIP_RECORD_NAME [female|male]]
//! ```

use std::collections::HashMap;

use sc_extract::{AssetConfig, AssetData, AssetSource, Datacore, Guid, RecordCollection};
use sc_items::Items;
use sc_items_visuals::Visuals;
use sc_vehicles::{Body, GeometryPaths, HullGeometry, Pilot, PortContainers, Vehicles};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let ship_name = args.next().unwrap_or_else(|| "DRAK_Golem".into());
    let body = match args.next().as_deref() {
        Some("male") => Body::Male,
        _ => Body::Female,
    };
    let install = sc_discovery::discover_primary()?;
    let assets = AssetSource::from_install(&install)?;
    let data = AssetData::extract(&assets, &AssetConfig::standard())?;
    let datacore = Datacore::parse(&assets, &data)?;
    let items = Items::build(datacore.records());
    let containers = PortContainers::build(&datacore, &assets);
    let vehicles = Vehicles::build(&datacore, &items, &containers, &assets);
    let visuals = Visuals::build(&datacore, &items);
    let paths = GeometryPaths::build(&datacore);
    let names: HashMap<Guid, String> = datacore
        .db()
        .all_records()
        .filter(|r| r.type_name() == Some("EntityClassDefinition"))
        .filter_map(|r| Some((r.id(), r.name()?.rsplit('.').next()?.to_string())))
        .collect();
    // A probe's label lookup, not a join.
    let (_, ship) = vehicles
        .iter()
        .find(|(g, _)| names.get(g).map(String::as_str) == Some(ship_name.as_str()))
        .ok_or("no ship")?;
    let hull = HullGeometry::read(&assets, ship, &ship.stock, &vehicles, &visuals, &paths)
        .ok_or("no hull")?;
    let pilot = Pilot::read(&assets, body).ok_or("no pilot skeleton")?;

    for seat in hull.placements.iter().filter(|p| p.sit.is_some()) {
        let name = names.get(&seat.item).map(String::as_str).unwrap_or("?");
        let Some(eye) = pilot.eye(&assets, seat, &visuals) else {
            println!("{} ({name}): no eye (see debug log)", seat.path);
            continue;
        };
        let [x, y, z] = eye.position;
        let [fx, fy, fz] = eye.forward;
        println!(
            "{} ({name}, {body:?}): idle {}\n  eye [{x:.3} {y:.3} {z:.3}] forward [{fx:.4} {fy:.4} {fz:.4}] sway ±[{:.4} {:.4} {:.4}]",
            seat.path, eye.idle, eye.sway[0], eye.sway[1], eye.sway[2]
        );
        for fov in [60.0f32, 84.0] {
            let [x, y, z] = eye.at_fov(fov);
            println!("  camera at vertical FOV {fov}: [{x:.3} {y:.3} {z:.3}]");
        }
    }
    Ok(())
}
