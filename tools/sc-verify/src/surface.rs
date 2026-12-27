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

pub const CHECKS: &[Check] = &[
    ("surface::flight", flight),
    ("surface::outposts", outposts),
    ("surface::ore_points", ore_points),
    ("surface::ground_types", ground_types),
];

/// Body-frame positions, and the ground height under them as the client's
/// display info printed both (LIVE 5.0, 2026-12-27). Over Pyro VI, 12 degrees
/// south: 131 km up to standing on the ground, 360 to 2,300 m high.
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

/// Over Pyro II, 31 degrees south, where the polar tiling counts fully.
const FLIGHT_SOUTH: &[([f64; 3], f64)] = &[
    ([373852.034284, -263163.628119, -269438.320124], 770.0),
    ([373748.169781, -262591.448195, -269847.318374], 809.5),
    ([373743.008789, -262033.958607, -270062.552474], 816.1875),
    ([373645.590432, -262074.564891, -270097.065531], 802.1875),
    ([373593.916612, -262049.865017, -270161.400208], 784.8125),
    ([373586.100780, -262006.711254, -270210.184616], 786.125),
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
    let south = Surface::read(&w.assets, &ecosystems, body(w, "pyro2")?)?.ok_or("no terrain")?;
    let off: Vec<f64> = (FLIGHT_SOUTH.iter())
        .map(|(position, printed)| south.height(*position) - printed)
        .collect();
    assert!(off.iter().all(|o| o.abs() < 0.1), "Pyro II: {off:.2?}");
    let start = Instant::now();
    let sum: f64 = (0..100_000)
        .map(|i| f64::from(i).sin_cos())
        .map(|(sin, cos)| surface.height([cos, sin, cos * sin]))
        .sum();
    assert!(sum.is_finite());
    Ok(format!(
        "{} points, at most {worst:.3} m off; Pyro II {off:.2?}; read in {read:.1} s, 100,000 heights in {:.2} s",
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

/// Deposits visited on Pyro II lie at a point the library names. The rocks of
/// the first two were scanned and come from the seed there
/// (`mining::scanned_surface_rocks`).
fn ore_points(w: &World) -> Outcome {
    /// Near Sunset Mesa (2026-12-27), as worked out before the visit: the
    /// direction of the place and its seed.
    const VISITED: &[([f64; 3], u32)] = &[
        ([373_591.66, -262_047.42, -270_116.85], 1_450_415_381),
        ([375_251.69, -261_087.23, -268_766.96], 1_307_337_004),
        ([374_959.16, -260_458.67, -269_831.68], 1_979_936_187),
    ];
    let ecosystems = Ecosystems::build(&w.assets)?;
    let pyro2 = body(w, "pyro2")?;
    let surface = Surface::read(&w.assets, &ecosystems, pyro2)?.ok_or("no terrain")?;
    for (place, seed) in VISITED {
        let points: Vec<_> = surface.ore_points(*place, 2_000.0).ok_or("v4")?.collect();
        let point = (points.iter().find(|p| p.seed == *seed))
            .ok_or_else(|| format!("no point with seed {seed} among {points:?}"))?;
        let ground = surface.ground(*place);
        let off = length(std::array::from_fn(|i| point.position[i] - ground[i]));
        assert!(off < 0.1, "{seed} is {off:.1} m off");
    }
    // Found by chance on another shard: where the photos of its rocks were
    // taken on foot, so measured, not worked out. Of all places on a body,
    // 1 in 130 is this near to an ore point.
    const FOUND: [[f64; 3]; 2] = [
        [-477_896.9, 229_573.5, -9_751.85],
        [-477_905.5, 229_558.7, -9_747.74],
    ];
    let near = FOUND.map(|at| {
        let from = surface.ground(at);
        (surface.ore_points(at, 1_000.0).into_iter().flatten())
            .map(|p| length(std::array::from_fn(|i| p.position[i] - from[i])))
            .fold(f64::INFINITY, f64::min)
    });
    assert!(
        near.iter().all(|n| *n < 30.0),
        "found by chance: {near:.1?} m off"
    );
    // One point per cell, over the edges of the cube's faces too.
    let mut density = Vec::new();
    for at in [
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.2],
        [1.0, -1.0, 1.0],
        [0.1, 0.2, -1.0],
    ] {
        let start = Instant::now();
        let points: Vec<_> = surface.ore_points(at, 20_000.0).ok_or("v4")?.collect();
        let took = start.elapsed().as_secs_f64() * 1e6 / points.len() as f64;
        let cells: f64 = points.iter().map(|p| p.cell_area).sum();
        density.push((cells / (std::f64::consts::PI * 20_000.0f64.powi(2)), took));
    }
    // In the third place, a corner, cells are slanted by up to 30 degrees.
    for (i, (share, _)) in density.iter().enumerate() {
        let most = if i == 2 { 1.16 } else { 1.03 };
        assert!((0.97..most).contains(share), "{density:.3?}");
    }
    let nyx = Surface::read_with_ground_types(&w.assets, &ecosystems, body(w, "nyx1")?)?
        .ok_or("no terrain")?;
    assert!(nyx.ore_points([1.0, 0.0, 0.0], 1_000.0).is_none());
    assert!(nyx.ground_type([1.0, 0.0, 0.0]).is_none());
    Ok(format!(
        "{} deposits, another {near:.1?} m from its photos; share of the ground covered and µs per point: {density:.3?}",
        VISITED.len()
    ))
}

/// The ground where Pyro VI was photographed: among the mushroom rocks and
/// spiky corals that only the objects of `desert_grey_02` hold.
fn ground_types(w: &World) -> Outcome {
    const STANDING: &[[f64; 3]] = &[
        [-185_499.8, 210_635.2, -59_635.7],
        [-185_506.1, 210_625.4, -59_629.5],
        [-185_533.4, 210_611.3, -59_607.8],
        [-185_538.3, 210_601.4, -59_607.3],
        [-185_549.2, 210_591.6, -59_608.5],
        [-185_586.7, 210_564.1, -59_576.9],
        [-185_587.9, 210_563.2, -59_577.1],
        [-185_593.2, 210_558.9, -59_597.0],
        [-185_604.7, 210_549.9, -59_598.4],
        [-185_658.5, 210_500.4, -59_659.9],
        [-185_684.7, 210_477.2, -59_664.9],
        [-185_677.5, 210_475.0, -59_686.0],
        [-185_659.1, 210_486.6, -59_696.9],
    ];
    let ecosystems = Ecosystems::build(&w.assets)?;
    let pyro6 = body(w, "pyro6")?;
    let surface =
        Surface::read_with_ground_types(&w.assets, &ecosystems, pyro6)?.ok_or("no terrain")?;
    let found: Vec<_> = (STANDING.iter())
        .map(|p| surface.ground_type(*p).and_then(|g| g.brush))
        .collect();
    let right = (found.iter())
        .filter(|b| **b == Some("desert_grey_02"))
        .count();
    assert!(right >= 10, "{right}: {found:?}");
    Ok(format!("{right} of {} spots", found.len()))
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
