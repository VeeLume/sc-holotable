//! `sc-surface`.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use sc_extract::object_container::{Socpak, decode};
use sc_extract::{AssetSource, RecordCollection};
use sc_locations::Body;
use sc_surface::{Ecosystems, Surface};

use crate::world::World;
use crate::{Check, Outcome};

pub const CHECKS: &[Check] = &[("surface::flight", flight), ("surface::outposts", outposts)];

/// Body-frame positions over Pyro VI and the ground height under them, as
/// the client's display info printed both (LIVE 5.0, 2026-12-27): 131 km up
/// to standing on the ground, 360 to 2,300 m high.
const FLIGHT: &[([f64; 3], f64)] = &[
    ([-292743.108285, 278743.922554, -90445.403805], 364.375),
    ([-221833.097693, 212784.764481, -69697.558283], 426.0625),
    ([-199394.773167, 204363.240219, -62614.573917], 1617.84375),
    ([-196146.362322, 205063.820274, -61390.517263], 2300.40625),
    ([-192348.108520, 206147.207542, -60075.073087], 2183.53125),
    ([-187730.329746, 208827.019508, -58699.474692], 1731.5625),
    ([-185499.8, 210635.2, -59635.7], 1936.90625),
    ([-185707.283471, 210462.727348, -59725.096165], 1944.78125),
    ([-180223.412193, 214661.047775, -60099.677341], 1215.4375),
    ([-175122.321376, 218381.649063, -60171.762896], 921.53125),
    ([-170737.806061, 222107.836609, -60042.741496], 1294.03125),
    ([-163965.489025, 227438.292213, -60181.594955], 1393.75),
    ([-159588.915844, 231253.873116, -60032.741424], 1898.96875),
    ([-155338.589162, 234604.374672, -58861.302263], 2147.4375),
];

fn body<'a>(w: &'a World, id: &str) -> Result<&'a Body, String> {
    (w.bodies().values())
        .find(|b| b.short_id() == id)
        .ok_or(format!("no {id}"))
}

/// The height is the one the client prints.
fn flight(w: &World) -> Outcome {
    let ecosystems = Ecosystems::build(&w.assets)?;
    let pyro6 = body(w, "pyro6")?;
    let start = Instant::now();
    let surface = Surface::read(&w.assets, &ecosystems, pyro6)?.ok_or("no terrain")?;
    let read = start.elapsed().as_secs_f64();
    let mut worst = 0.0f64;
    for (position, printed) in FLIGHT {
        let off = (surface.height(*position) - printed).abs();
        assert!(off < 0.1, "{off:.2} m off at {position:?}");
        worst = worst.max(off);
    }
    let start = Instant::now();
    let sum: f64 = (0..100_000)
        .map(|i| f64::from(i).sin_cos())
        .map(|(sin, cos)| surface.height([cos, sin, cos * sin]))
        .sum();
    assert!(sum.is_finite());
    Ok(format!(
        "{} points, at most {worst:.3} m off; read in {read:.1} s, 100,000 heights in {:.2} s",
        FLIGHT.len(),
        start.elapsed().as_secs_f64()
    ))
}

/// What a body container places on its ground stands on it: at least two of
/// five places within 25 cm, where terrain varies by hundreds of metres. The
/// others are not all outposts: on Pyro I half are pillars and halls of a
/// facility that hang above the ground or reach below it. Nyx I (the newer
/// planet format) has nine places, up to 1.5 m off. Every body but the gas
/// giants and ArcCorp has terrain.
fn outposts(w: &World) -> Outcome {
    const BARE: [&str; 3] = ["pyro5", "stanton2", "stanton3"];
    let ecosystems = Ecosystems::build(&w.assets)?;
    let bodies: Vec<&Body> = w.bodies().values().collect();
    let next = AtomicUsize::new(0);
    let found: Mutex<Vec<(&str, Vec<f64>)>> = Mutex::new(Vec::new());
    // Few at a time: each holds up to 140 MB.
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while let Some(body) = bodies.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let surface = Surface::read(&w.assets, &ecosystems, body).expect("it reads");
                    let id = body.short_id();
                    assert_eq!(surface.is_none(), BARE.contains(&id), "{id}");
                    let Some(surface) = surface else { continue };
                    assert_eq!(surface.radius(), body.radius, "{id}");
                    let off: Vec<f64> = placements(&w.assets, body)
                        .into_iter()
                        .map(|p| length(p) - surface.radius() - surface.height(p))
                        .filter(|off| off.abs() < 500.0)
                        .map(f64::abs)
                        .collect();
                    found.lock().expect("no panic holds it").push((id, off));
                }
            });
        }
    });
    let mut found = found.into_inner().expect("no panic holds it");
    found.sort_by_key(|(id, _)| *id);
    let (mut out, mut low) = (String::new(), Vec::new());
    let (mut places, mut standing) = (0, 0);
    for (id, off) in &found {
        let on = off.iter().filter(|&&o| o < 0.25).count();
        out += &format!("\n      {id:10} {on:4} of {:4} places", off.len());
        if on * 5 < off.len() * 2 && id != &"nyx1" {
            low.push(*id);
        }
        places += off.len();
        standing += on;
    }
    assert!(low.is_empty(), "too few on the ground of {low:?}:{out}");
    assert!(places > 1500, "{places} places");
    Ok(format!(
        "{standing} of {places} stand within 25 cm of the ground{out}"
    ))
}

/// Where a body's container puts its direct children, in the body's frame.
fn placements(assets: &AssetSource, body: &Body) -> Vec<[f64; 3]> {
    let bytes = assets
        .read_data(&body.container)
        .expect("it was read before");
    let mut pak = Socpak::open(bytes).expect("it was read before");
    let wanted = format!("{}.xml", body.short_id());
    let Some(xml) = (0..pak.len()).find(|&i| {
        let name = pak.name(i).unwrap_or_default().to_ascii_lowercase();
        name.rsplit(['/', '\\']).next() == Some(&wanted)
    }) else {
        return Vec::new();
    };
    let root = decode(&pak.read(xml).expect("a member")).expect("an XML file");
    let root = root.expect("not empty");
    (root.children_named("ChildObjectContainers"))
        .flat_map(|c| c.children_named("Child"))
        .filter_map(|c| {
            let mut parts = c.attr("pos")?.split(',').map(|v| v.trim().parse().ok());
            Some([parts.next()??, parts.next()??, parts.next()??])
        })
        .collect()
}

fn length(p: [f64; 3]) -> f64 {
    p.iter().map(|c| c * c).sum::<f64>().sqrt()
}
