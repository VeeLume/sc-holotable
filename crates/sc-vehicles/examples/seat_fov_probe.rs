//! Seat FOV requests and the global FOV limits. Raw layer: every
//! `SuggestedFOVSetup` record (FOV, mode, how many seats reference it) and
//! every `ActorFOVViewParams` record with what references it (nothing: the
//! client picks them). Curated: `FovLimits::build` and the seat requests
//! `Visuals` reads, with the rendered FOV for the install's own setting.
//!
//! ```bash
//! cargo run -p sc-vehicles --release --example seat_fov_probe
//! ```

use std::collections::HashMap;

use sc_extract::{AssetConfig, AssetData, AssetSource, Datacore};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let install = sc_discovery::discover_primary()?;
    let assets = AssetSource::from_install(&install)?;
    let data = AssetData::extract(&assets, &AssetConfig::minimal())?;
    let datacore = Datacore::parse(&assets, &data)?;
    let db = datacore.db();
    let store = datacore.records();
    let pools = &store.pools;
    let name = |g: &sc_extract::Guid| {
        db.record(g)
            .and_then(|r| r.name().map(str::to_string))
            .unwrap_or_default()
    };
    let mut users: HashMap<sc_extract::Guid, usize> = HashMap::new();
    let mut seats = 0;
    for h in pools.multi_feature.scitem_seat_params.iter().flatten() {
        seats += 1;
        if let Some(g) = h.seat_fov {
            *users.entry(g).or_default() += 1;
        }
    }
    println!(
        "{seats} seat params, {} with a seatFOV",
        users.values().sum::<usize>()
    );
    for (g, h) in &store.records.multi_feature.suggested_fovsetup {
        if let Some(s) = h.get(pools) {
            println!(
                "  SuggestedFOVSetup {:<50} fov {:>5} mode {:<32} seats {}",
                name(g),
                s.suggested_fov,
                s.mode.as_dcb_str(),
                users.get(g).copied().unwrap_or(0)
            );
        }
    }
    let graph = sc_extract::ReferenceGraph::from_database(db);
    for (g, h) in &store.records.multi_feature.actor_fovview_params {
        if let Some(p) = h.get(pools) {
            let lim = p.global_vertical_fovlimit.and_then(|v| v.get(pools));
            let from: Vec<String> = graph.incoming(g).iter().map(&name).collect();
            println!(
                "  ActorFOVViewParams {} {g} limit {:?} lerp {} referenced by {from:?}",
                name(g),
                lim.map(|v| (v.x, v.y)),
                p.global_fovlerp_speed
            );
        }
    }

    let limits = sc_vehicles::FovLimits::build(&datacore).ok_or("FOVGlobalSettings")?;
    let items = sc_items::Items::build(store);
    let visuals = sc_items_visuals::Visuals::build(&datacore, &items);
    let mut requests: HashMap<String, usize> = HashMap::new();
    for (_, v) in sc_extract::RecordCollection::iter(&visuals) {
        if let Some(seat) = &v.seat {
            *requests.entry(format!("{:?}", seat.fov)).or_default() += 1;
        }
    }
    println!("\ncurated: {limits:?}");
    for (r, n) in &requests {
        println!("  {n:>4} seat items request {r}");
    }
    let player = install.profile().ok().and_then(|p| p.fov);
    let pilot = sc_items_visuals::FovRequest {
        fov: 60.0,
        mode: sc_items_visuals::FovMode::ApplyIfBigger,
    };
    for fov in player.into_iter().chain([50.0, 95.0]) {
        println!(
            "  player {fov} -> rendered {:?} in a 60 ApplyIfBigger seat",
            limits.rendered(fov, Some(&pilot))
        );
    }
    Ok(())
}
