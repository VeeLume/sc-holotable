//! Where a ship's HUD card and its pilot's eye sit (DRAK Golem by default):
//! the stock loadout placed in the ship frame (x right, y forward, z up,
//! metres), the HUD projector on the dashboard's `display_hud` port, the
//! pilot seat and the helper nodes its geometry carries.
//!
//! LIVE 4.10, Golem: the projector hangs on the dashboard's `hud_plane`
//! (the port's `AttachmentImplementation` helper, turned 90° about x) at
//! (0.008, 7.316, 0.309), axes x right, y down, z forward; the base eye
//! (`r_DisplayInfo`, FOV 60) is (0, 6.61, 0.30), 0.706 m behind it. The
//! seated stance's view offset puts the eye 27 cm too far forward, so the
//! eye is measured, not derived.
//!
//! Animated seats are shown in their seated pose, as `HullGeometry` places
//! them: the end of their `SeatState` `Retract` clip. The GAMA Hyun's seat
//! (`gama_kit_seat_02_a.cga`) is bound lowered out of the ship for
//! boarding; seated, `Sit_Pos_Pilot` is at (0, 10.489, 1.784) and the
//! projector at (0, 11.238, 2.523), axes as the Golem's. The base eye
//! (`r_DisplayInfo`, FOV 60) is (0, 10.40, 2.51): 0.838 m behind it, and
//! 9 cm behind / 0.73 m above the sit node (Golem: 11 cm / 0.79 m).
//!
//! ```bash
//! cargo run -p sc-vehicles --release --example hud_projection_probe [-- SHIP_RECORD_NAME]
//! ```

use std::collections::HashMap;

use sc_extract::{
    AssetConfig, AssetData, AssetSource, Datacore, Guid, MeshGeometry, RecordCollection,
};
use sc_items::Items;
use sc_vehicles::{GeometryPaths, HullGeometry, PortContainers, Vehicles, apply, mul};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let install = sc_discovery::discover_primary()?;
    println!("{} v{}", install.channel, install.short_version());
    let assets = AssetSource::from_install(&install)?;
    let data = AssetData::extract(&assets, &AssetConfig::standard())?;
    let datacore = Datacore::parse(&assets, &data)?;
    let items = Items::build(datacore.records());
    let containers = PortContainers::build(&datacore, &assets);
    let vehicles = Vehicles::build(&datacore, &items, &containers, &assets);
    let paths = GeometryPaths::build(&datacore);
    let visuals = sc_items_visuals::Visuals::build(&datacore, &items);
    let names: HashMap<Guid, String> = datacore
        .db()
        .all_records()
        .filter(|r| r.type_name() == Some("EntityClassDefinition"))
        .filter_map(|r| Some((r.id(), r.name()?.rsplit('.').next()?.to_string())))
        .collect();
    let ship_name = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "DRAK_Golem".into());
    // A probe's label lookup, not a join.
    let (_, ship) = vehicles
        .iter()
        .find(|(g, _)| names.get(g) == Some(&ship_name))
        .ok_or("no ship")?;
    let hull = HullGeometry::read(&assets, ship, &ship.stock, &vehicles, &visuals, &paths)
        .ok_or("no hull")?;

    println!("\nplacements (ship frame):");
    for p in &hull.placements {
        let lower = p.path.to_ascii_lowercase();
        if !["seat", "dashboard", "hud", "cab", "turret"]
            .iter()
            .any(|k| lower.contains(k))
        {
            continue;
        }
        let t = p.transform;
        println!(
            "  {:<55} {:<45} at [{:.3} {:.3} {:.3}]  x-axis [{:.3} {:.3} {:.3}] y-axis [{:.3} {:.3} {:.3}]",
            p.path,
            names.get(&p.item).map(String::as_str).unwrap_or("?"),
            t[0][3],
            t[1][3],
            t[2][3],
            t[0][0],
            t[1][0],
            t[2][0],
            t[0][1],
            t[1][1],
            t[2][1],
        );
        // The item mesh's bounds, carried into the ship frame.
        if let Some(b) = &p.bounds {
            let pts: Vec<[f32; 3]> = b.corners().iter().map(|c| apply(&t, *c)).collect();
            let lo: [f32; 3] =
                std::array::from_fn(|i| pts.iter().map(|q| q[i]).fold(f32::MAX, f32::min));
            let hi: [f32; 3] =
                std::array::from_fn(|i| pts.iter().map(|q| q[i]).fold(f32::MIN, f32::max));
            println!(
                "      bounds ship x {:.3}..{:.3}  y {:.3}..{:.3}  z {:.3}..{:.3}",
                lo[0], hi[0], lo[1], hi[1], lo[2], hi[2]
            );
        }
        // The item's own helper nodes, local to its frame.
        let Some(path) = paths.get(&p.item) else {
            continue;
        };
        match MeshGeometry::read(&assets, path) {
            Ok(mut g) => {
                // The seated pose, as HullGeometry places the item's children.
                if let Some((clip, frame)) = seated_pose(&assets, &visuals, &p.item, path) {
                    let posed = clip.pose_nodes(&g.nodes, frame);
                    for (n, t) in g.nodes.iter_mut().zip(posed) {
                        n.transform = t;
                    }
                }
                for (i, n) in g.nodes.iter().enumerate() {
                    let l = n.name.to_ascii_lowercase();
                    if !(l.contains("sit")
                        || l.contains("eye")
                        || l.contains("hud")
                        || l.contains("camera"))
                    {
                        continue;
                    }
                    // Compose the node's parent chain, then the item's frame.
                    let mut local = n.transform;
                    let mut at = g.nodes[i].parent;
                    while let Some(j) = at {
                        local = mul(&g.nodes[j].transform, &local);
                        at = g.nodes[j].parent;
                    }
                    let world = mul(&p.transform, &local);
                    let o = apply(&world, [0.0, 0.0, 0.0]);
                    let fwd = apply(&world, [0.0, 1.0, 0.0]);
                    let up = apply(&world, [0.0, 0.0, 1.0]);
                    println!(
                        "      node {:<30} ship [{:.3} {:.3} {:.3}]  +y→ [{:.3} {:.3} {:.3}]  +z→ [{:.3} {:.3} {:.3}]",
                        n.name,
                        o[0],
                        o[1],
                        o[2],
                        fwd[0] - o[0],
                        fwd[1] - o[1],
                        fwd[2] - o[2],
                        up[0] - o[0],
                        up[1] - o[1],
                        up[2] - o[2],
                    );
                }
            }
            Err(e) => println!("      geometry {path}: {e}"),
        }
    }
    Ok(())
}

/// The end of the item's `SeatState` `Retract` clip (see `HullGeometry::read`).
fn seated_pose(
    assets: &AssetSource,
    visuals: &sc_items_visuals::Visuals,
    item: &Guid,
    geometry: &str,
) -> Option<(sc_extract::AnimationClip, f32)> {
    use sc_extract::{AnimationClips, AnimationDatabase, ChrParams};
    let adb = visuals.get(item)?.animation_database.as_deref()?;
    let adb = AnimationDatabase::read(assets, &AnimationDatabase::record_path(adb)).ok()?;
    let play = adb
        .fragment("SeatState", "Retract")?
        .layers
        .first()?
        .first()?
        .clone();
    let params = ChrParams::read(assets, &ChrParams::path_for(geometry)).ok()?;
    let clip = AnimationClips::read(assets, params.clip(&play.name)?)
        .ok()?
        .clips
        .into_iter()
        .next()?;
    let frame = if play.speed < 0.0 {
        0.0
    } else {
        f32::from(clip.last_frame())
    };
    Some((clip, frame))
}
