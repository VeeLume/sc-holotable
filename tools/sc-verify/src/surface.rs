//! `sc-surface`.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use sc_extract::object_container::{Socpak, chunks_of, decode};
use sc_extract::{AssetSource, RecordCollection, Texture, TextureFormat, Value};
use sc_locations::{Body, InteriorContainer, InteriorRoot, NestedContainers};
use sc_surface::{
    Air, AirDensity, ColorFilters, Ecosystems, GroundTexture, ObjectPresets, Picture, Suns, Surface,
};

use crate::world::World;
use crate::{Check, Outcome};

pub const CHECKS: &[Check] = &[
    ("surface::flight", flight),
    ("surface::outposts", outposts),
    ("surface::clearings", clearings),
    ("surface::ore_points", ore_points),
    ("surface::ground_types", ground_types),
    ("surface::objects", objects),
    ("surface::layouts", layouts),
    ("surface::ground_cover", ground_cover),
    ("surface::colors", colors),
    ("surface::textures", textures),
    ("surface::photographs", photographs),
    ("surface::suns", suns),
    ("surface::color_filters", color_filters),
    ("surface::air", air),
    ("surface::air_density", air_density),
];

/// Body-frame positions, and the ground height under them as the client's
/// display info printed both (LIVE 5.0, 2026-12-27): that of the bare ground,
/// also over a place 400 m below. Over Pyro VI, 12 degrees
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
        let off = (surface.bare_height(*position) - printed).abs();
        assert!(off < 0.1, "{off:.2} m off at {position:?}");
        worst = worst.max(off);
    }
    let south = Surface::read(&w.assets, &ecosystems, body(w, "pyro2")?)?.ok_or("no terrain")?;
    let off: Vec<f64> = (FLIGHT_SOUTH.iter())
        .map(|(position, printed)| south.bare_height(*position) - printed)
        .collect();
    assert!(off.iter().all(|o| o.abs() < 0.1), "Pyro II: {off:.2?}");
    let start = Instant::now();
    let sum: f64 = (0..100_000)
        .map(|i| f64::from(i).sin_cos())
        .map(|(sin, cos)| surface.bare_height([cos, sin, cos * sin]))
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
    /// Body, how far its places are off the bare ground, and [`parts`].
    type Found<'a> = (&'a str, Vec<f64>, [usize; 3]);
    const BARE: [&str; 3] = ["pyro5", "stanton2", "stanton3"];
    let ecosystems = Ecosystems::build(&w.assets)?;
    let bodies: Vec<&Body> = w.bodies().values().collect();
    let next = AtomicUsize::new(0);
    let found: Mutex<Vec<Found>> = Mutex::new(Vec::new());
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
                        .map(|p| length(p) - surface.radius() - surface.bare_height(p))
                        .filter(|off| off.abs() < 500.0)
                        .map(f64::abs)
                        .collect();
                    let row = (id, off, parts(&w.assets, body, &surface));
                    found.lock().expect("no panic holds it").push(row);
                }
            });
        }
    });
    let mut found = found.into_inner().expect("no panic holds it");
    found.sort_by_key(|(id, ..)| *id);
    let (mut out, mut low) = (String::new(), Vec::new());
    let (mut places, mut standing, mut all) = (0, 0, [0; 3]);
    for (id, off, parts) in &found {
        let on = off.iter().filter(|&&o| o < 0.25).count();
        let [moved, bare, level] = *parts;
        out += &format!(
            "\n      {id:10} {on:4} of {:4} places; {level:4} of {moved:5} parts, {bare:3} before",
            off.len()
        );
        // On moons nearly all parts are those of bunkers below the ground,
        // and what stands on it does so by chance.
        if level + bare > 100 && level < bare * 5 {
            low.push(*id);
        }
        all = std::array::from_fn(|i| all[i] + parts[i]);
        if on * 5 < off.len() * 2 && id != &"nyx1" {
            low.push(*id);
        }
        places += off.len();
        standing += on;
    }
    assert!(low.is_empty(), "too few on the ground of {low:?}:{out}");
    assert!(places > 1500, "{places} places");
    let [moved, bare, level] = all;
    assert!(level > bare * 5, "{level} against {bare}:{out}");
    Ok(format!(
        "{standing} of {places} places stand within 25 cm of the bare ground, {level} of {moved} \
         parts within 5 cm of the levelled one, {bare} of the bare one{out}"
    ))
}

/// The parts of places where the ground is moved by 25 cm or more, how many of
/// them stand within 5 cm of the bare ground, and how many of the levelled
/// one. Without parts that level it themselves and what is 5 m around those,
/// which are on it by the rule.
fn parts(assets: &AssetSource, body: &Body, surface: &Surface) -> [usize; 3] {
    let marks = ["modificationobject.xml", "terrainmodifier.xml"];
    let (levels, others) = nested_parts(assets, body, &marks);
    let cell = |p: [f64; 3]| p.map(|c| (c / 5.0).floor() as i64);
    let mut near = HashSet::new();
    for [x, y, z] in levels.into_iter().map(cell) {
        near.extend((0..27).map(|i| [x + i % 3 - 1, y + i / 3 % 3 - 1, z + i / 9 - 1]));
    }
    let mut out = [0; 3];
    for at in others.into_iter().filter(|p| !near.contains(&cell(*p))) {
        let over = length(at) - surface.radius();
        let [bare, level] = [surface.bare_height(at), surface.height(at)].map(|h| over - h);
        if (bare - level).abs() >= 0.25 {
            out[0] += 1;
            out[1] += usize::from(bare.abs() < 0.05);
            out[2] += usize::from(level.abs() < 0.05);
        }
    }
    out
}

/// Where the parts of a body's places are: those with a file that ends in one
/// of `marks`, and all others.
fn nested_parts(
    assets: &AssetSource,
    body: &Body,
    marks: &[&str],
) -> (Vec<[f64; 3]>, Vec<[f64; 3]>) {
    let root = InteriorRoot::new(body.container.clone());
    let nested = NestedContainers::read(assets, &[root], f64::INFINITY, |pak, _| {
        Ok((0..pak.len()).any(|i| {
            let name = pak.name(i).unwrap_or_default().to_ascii_lowercase();
            marks.iter().any(|mark| name.ends_with(mark))
        }))
    })
    .expect("it was read before");
    let (marked, others): (Vec<_>, Vec<_>) = (nested.containers.iter())
        .filter(|c| c.parent.is_some())
        .partition(|c| nested.contents_of(c) == Some(&true));
    let at = |list: Vec<&InteriorContainer>| {
        let at = list.into_iter().map(|c| c.transform.map(|row| row[3]));
        at.filter(|p| length(*p) > 1_000.0).collect()
    };
    (at(marked), at(others))
}

/// Rocks and plants keep away from buildings: at parts on the ground of
/// Hurston that clear it there are far fewer than 150 m beside them. Placed
/// trees and heaps of sand do not clear it.
fn clearings(w: &World) -> Outcome {
    const LUDLOW: [f64; 3] = [-878_661.6, -467_857.4, 111_092.0];
    let ecosystems = Ecosystems::build(&w.assets)?;
    let presets = ObjectPresets::build(&w.assets)?;
    let hurston = body(w, "stanton1")?;
    let start = Instant::now();
    let surface = Surface::read_with_ground_types(&w.assets, &ecosystems, hurston)?;
    let surface = surface.ok_or("no terrain")?;
    let read = start.elapsed().as_millis();
    let (clearing, _) = nested_parts(&w.assets, hurston, &["planetarea.xml"]);
    let around = |p: [f64; 3]| {
        surface
            .objects(&presets, p, 3.0, 0)
            .map_or(0, Iterator::count)
    };
    let (mut at, mut beside, mut parts) = (0, 0, 0);
    for p in clearing.into_iter().step_by(4) {
        if (length(p) - surface.radius() - surface.height(p)).abs() < 0.5 {
            parts += 1;
            at += around(p);
            beside += around([p[0], p[1], p[2] + 150.0]);
        }
    }
    let middle = surface.ground(LUDLOW);
    let mut rings = [0; 10];
    for o in (surface.objects(&presets, LUDLOW, 200.0, 0)).ok_or("v4")? {
        let far = length(std::array::from_fn(|i| o.position[i] - middle[i]));
        rings[(far / 20.0) as usize % 10] += 1;
    }
    let start = Instant::now();
    let sum: f64 = (0..100_000)
        .map(|i| f64::from(i) / 317.0)
        .map(|i| surface.height([LUDLOW[0], LUDLOW[1] + i, LUDLOW[2]]))
        .sum();
    assert!(sum.is_finite());
    let took = start.elapsed().as_micros() as f64 / 1e5;
    let holes = surface.holes().count();
    let found = format!(
        "{at} rocks and plants within 3 m of {parts} parts on Hurston, {beside} as near to the \
         same places moved 150 m; every 20 m from Ludlow's middle: {rings:?}; {holes} holes; \
         read in {read} ms, {took:.2} µs per height"
    );
    assert!(parts > 200 && beside > 25 && at * 10 < beside, "{found}");
    assert!(holes > 100, "{found}");
    Ok(found)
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

/// Rocks and corals on the ground of Pyro VI. Each was found on a photograph
/// (LIVE 5.0, 2026-12-27) with this model at this place: drawn with the
/// client's camera, its outline lies on the thing in the picture. The numbers
/// are the rule's own, which a photograph gives to a metre or so.
fn objects(w: &World) -> Outcome {
    const SEEN: &[(&str, [f64; 3])] = &[
        ("coral_cacti_01_a", [-185_497.5, 210_635.1, -59_631.8]),
        ("spiky_coral_01_a", [-185_500.7, 210_633.8, -59_617.3]),
        ("coral_cacti_01_a", [-185_494.3, 210_640.9, -59_616.9]),
        ("spiky_coral_01_c", [-185_509.0, 210_617.5, -59_623.8]),
        ("coral_cacti_01_a", [-185_590.1, 210_551.9, -59_631.9]),
        ("spiky_coral_01_b", [-185_586.7, 210_562.0, -59_590.5]),
        ("spiky_coral_01_b", [-185_581.2, 210_566.6, -59_571.5]),
        ("spiky_coral_01_a", [-185_685.6, 210_472.2, -59_664.8]),
        ("coral_cacti_01_a", [-185_662.4, 210_494.8, -59_661.7]),
        ("concave_01_bld_d", [-185_549.9, 210_588.3, -59_612.8]),
        ("spiky_coral_01_b", [-185_524.0, 210_627.3, -59_561.2]),
        ("concave_01_bld_d", [-185_615.0, 210_535.5, -59_615.5]),
        (
            "round_smooth_03_plr_a_11m",
            [-185_671.3, 210_490.1, -59_674.6],
        ),
        (
            "round_smooth_03_plr_a_11m",
            [-185_595.4, 210_564.6, -59_584.4],
        ),
        // One group, whose point the climate gives to it by a hair.
        ("plates_coral_01_a", [-185_603.4, 210_546.7, -59_604.2]),
        ("concave_01_bld_d", [-185_608.1, 210_540.1, -59_619.0]),
        ("concave_01_plt_b", [-185_607.7, 210_543.2, -59_604.8]),
        ("concave_01_plt_a", [-185_607.6, 210_540.1, -59_608.5]),
    ];
    const SQUARE_KM: f64 = 564.19;
    let ecosystems = Ecosystems::build(&w.assets)?;
    let presets = ObjectPresets::build(&w.assets)?;
    let read = |id| -> Result<Surface, Box<dyn std::error::Error>> {
        let body = body(w, id)?;
        Ok(Surface::read_with_ground_types(&w.assets, &ecosystems, body)?.ok_or("no terrain")?)
    };
    let pyro6 = read("pyro6")?;
    let near: Vec<_> = (pyro6.objects(&presets, SEEN[0].1, 300.0, 0))
        .ok_or("none")?
        .collect();
    let missing: Vec<_> = (SEEN.iter())
        .filter(|(model, at)| {
            !near.iter().any(|o| {
                o.recipe.model.ends_with(&format!("/{model}.cgf"))
                    && length(std::array::from_fn(|i| o.position[i] - at[i])) < 0.3
            })
        })
        .collect();
    assert!(missing.is_empty(), "{missing:?}");

    // What is asked for in parts is the same as in one go.
    let large = pyro6.objects(&presets, SEEN[0].1, 300.0, 2).ok_or("none")?;
    let large: Vec<_> = large.collect();
    let of_all: Vec<_> = near.iter().filter(|o| o.recipe.level >= 2).collect();
    assert!(!large.is_empty() && large.iter().eq(of_all), "by level");

    // Things stand on the ground they are placed on, all over every body.
    const SPOTS: i32 = 60;
    let ids: Vec<String> = (w.bodies().values())
        .map(|b| b.short_id().to_string())
        .filter(|id| id != "nyx1")
        .collect();
    let next = AtomicUsize::new(0);
    let rows = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while let Some(id) = ids.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let Ok(surface) = read(id) else { continue };
                    let start = Instant::now();
                    let (mut levels, mut far) = ([0; 11], 0);
                    let mut largest = std::collections::BTreeMap::new();
                    for i in 0..SPOTS {
                        let z = (f64::from(i) + 0.5) / f64::from(SPOTS) * 2.0 - 1.0;
                        let (y, x) = (f64::from(i) * 2.399_963).sin_cos();
                        let side = (1.0 - z * z).sqrt();
                        let at = [x * side, y * side, z];
                        let all = surface.objects(&presets, at, SQUARE_KM, 0);
                        for o in all.into_iter().flatten() {
                            levels[usize::from(o.recipe.level.min(10))] += 1;
                            let p = o.position;
                            let off = length(p) - surface.radius() - surface.height(p);
                            far += usize::from(off.abs() > 25.0);
                            if o.recipe.level >= 5 {
                                let name = o.recipe.model.rsplit('/').next().unwrap_or_default();
                                *largest.entry(name).or_insert(0) += 1;
                            }
                        }
                    }
                    let took = start.elapsed().as_millis() / SPOTS as u128;
                    let mut largest: Vec<_> = largest.into_iter().collect();
                    largest.sort_by_key(|(_, n)| -n);
                    largest.truncate(3);
                    let row = format!("{id:10} {took:3} ms {levels:?} far {far} {largest:?}");
                    rows.lock().expect("no panic").push((row, levels, far));
                }
            });
        }
    });
    let mut rows = rows.into_inner().expect("no panic");
    rows.sort();
    let table: Vec<_> = rows.iter().map(|(row, ..)| row.as_str()).collect();
    let table = table.join("\n      ");
    for (_, levels, far) in &rows {
        assert!(far * 100 <= levels.iter().sum::<usize>(), "{table}");
    }
    let nyx = read("nyx1")?;
    assert!(nyx.objects(&presets, [1.0, 0.0, 0.0], 100.0, 0).is_none());
    Ok(format!(
        "{} on photographs; by level in {SPOTS} square kilometres of each body:\n      {table}",
        SEEN.len()
    ))
}

/// Groups in a fixed layout: every one has its places, and trees of a forest on
/// microTech stand where two screenshots have them (LIVE 5.0, 2027-01-01), as
/// well as the camera's direction is known, which the client prints in whole
/// degrees. The numbers are the rule's own.
fn layouts(w: &World) -> Outcome {
    const SEEN: &[(&str, [f64; 3])] = &[
        ("picea_mariana_01_b", [-112_011.0, 963_124.1, -247_865.6]),
        ("picea_mariana_01_b", [-112_085.7, 963_095.6, -247_912.0]),
        ("picea_mariana_01_f", [-112_064.2, 963_103.4, -247_948.4]),
    ];
    let ecosystems = Ecosystems::build(&w.assets)?;
    let presets = ObjectPresets::build(&w.assets)?;
    let (mut groups, mut clusters) = (0, 0);
    for group in presets.values().flat_map(|p| &p.groups) {
        let has_cluster = group.objects.iter().any(|o| o.cluster);
        clusters += usize::from(has_cluster);
        if let Some(number) = group.layout {
            assert!(presets.layout(number).is_some(), "no layout {number}");
            groups += 1;
        } else {
            assert!(!has_cluster, "a cluster without a layout");
        }
    }
    let microtech = body(w, "stanton4")?;
    let surface = Surface::read_with_ground_types(&w.assets, &ecosystems, microtech)?;
    let surface = surface.ok_or("no terrain")?;
    let near = surface.objects(&presets, SEEN[0].1, 200.0, 0);
    let near: Vec<_> = near.ok_or("none")?.collect();
    let missing: Vec<_> = (SEEN.iter())
        .filter(|(model, at)| {
            !near.iter().any(|o| {
                o.recipe.model.ends_with(&format!("/{model}.cgf"))
                    && length(std::array::from_fn(|i| o.position[i] - at[i])) < 0.3
            })
        })
        .collect();
    assert!(missing.is_empty(), "{missing:?}");
    let in_layout = near.iter().filter(|o| o.group.layout.is_some()).count();
    Ok(format!(
        "{groups} groups, {clusters} with a cluster; {} trees on screenshots, of {in_layout} things around",
        SEEN.len()
    ))
}

/// The ground cover of one place on Pyro II is where photographs show it
/// (LIVE 5.0, 2026-12-27), and on every body it stands on the
/// ground or floats on the sea.
fn ground_cover(w: &World) -> Outcome {
    /// Where the stems of two dead shrubs, some four metres from the camera,
    /// put the shrub's origin.
    const SEEN: &[[f64; 3]] = &[
        [-477_968.13, 229_471.94, -9_769.12],
        [-477_969.77, 229_469.81, -9_770.82],
    ];
    const SPOTS: usize = 40;
    const DISTANCE: f64 = 100.0;
    let ecosystems = Ecosystems::build(&w.assets)?;
    let presets = ObjectPresets::build(&w.assets)?;
    let read = |id| -> Result<Surface, Box<dyn std::error::Error>> {
        let body = body(w, id)?;
        Ok(Surface::read_with_ground_types(&w.assets, &ecosystems, body)?.ok_or("no terrain")?)
    };
    let pyro2 = read("pyro2")?;
    let near: Vec<_> = (pyro2.ground_cover(&presets, SEEN[0], 30.0))
        .ok_or("none")?
        .filter(|o| o.recipe.model.ends_with("/dead_shrub_01_a.cgf"))
        .collect();
    let off: Vec<f64> = (SEEN.iter())
        .map(|at| {
            (near.iter())
                .map(|o| length(std::array::from_fn(|i| o.position[i] - at[i])))
                .fold(f64::MAX, f64::min)
        })
        .collect();
    assert!(off.iter().all(|off| *off < 0.5), "{off:.2?}");

    let ids: Vec<String> = (w.bodies().values())
        .map(|b| b.short_id().to_string())
        .filter(|id| id != "nyx1")
        .collect();
    let next = AtomicUsize::new(0);
    let rows = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while let Some(id) = ids.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let Ok(surface) = read(id) else { continue };
                    let start = Instant::now();
                    let (mut count, mut most) = (0, 0);
                    let (mut far, mut kinds) = (0, HashSet::new());
                    for at in spread(SPOTS) {
                        let all = surface.ground_cover(&presets, at, DISTANCE);
                        let before = count;
                        for o in all.into_iter().flatten() {
                            count += 1;
                            kinds.insert(o.recipe.model.as_str());
                            let p = o.position;
                            // Some things float on the sea. The deepest
                            // stones are sunk 1 m, square to the slope.
                            let up = length(p) - surface.radius();
                            let on_sea = surface.sea().is_some_and(|s| (up - s.height).abs() < 0.01);
                            let off = up - surface.height(p);
                            far += usize::from(off.abs() > 1.5 && !(on_sea && off > 0.0));
                        }
                        most = most.max(count - before);
                    }
                    let took = start.elapsed().as_millis() / SPOTS as u128;
                    let mean = count / SPOTS;
                    let row = format!(
                        "{id:10} {took:3} ms {mean:6} on average, {most:6} at most, {} models, {far} off",
                        kinds.len()
                    );
                    rows.lock().expect("no panic").push((id, row, far));
                }
            });
        }
    });
    let mut rows = rows.into_inner().expect("no panic");
    rows.sort();
    let table: Vec<_> = rows.iter().map(|(_, row, _)| row.as_str()).collect();
    let table = table.join("\n      ");
    assert!(rows.iter().all(|(_, _, far)| *far == 0), "{table}");
    let nyx = read("nyx1")?;
    assert!((nyx.ground_cover(&presets, [1.0, 0.0, 0.0], 100.0)).is_none());
    Ok(format!(
        "shrubs {off:.2?} m from the photographs; within {DISTANCE} m of {SPOTS} spots:\n      {table}"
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

/// The largest size of a DXT1 texture.
struct Dxt1<'a> {
    size: [usize; 2],
    blocks: &'a [[u8; 8]],
}

impl<'a> Dxt1<'a> {
    fn new(texture: &'a Texture) -> Result<Self, String> {
        let size = [texture.width(), texture.height()].map(|n| n as usize);
        if texture.format() != TextureFormat::FourCc(*b"DXT1") {
            return Err(format!("{:?}", texture.format()));
        }
        let blocks = texture.dds[128..].as_chunks::<8>().0;
        Ok(Self { size, blocks })
    }

    /// Red, green and blue of the texel at 0..1, 0..1.
    fn at(&self, uv: [f64; 2]) -> [f64; 3] {
        let [x, y] = [0, 1].map(|i| ((uv[i] * self.size[i] as f64) as usize).min(self.size[i] - 1));
        let block = self.blocks[y / 4 * (self.size[0] / 4) + x / 4];
        let ends = [[block[0], block[1]], [block[2], block[3]]].map(u16::from_le_bytes);
        let [a, b] = ends.map(|c| {
            [
                f64::from(c >> 11) * 255.0 / 31.0,
                f64::from(c >> 5 & 63) * 255.0 / 63.0,
                f64::from(c & 31) * 255.0 / 31.0,
            ]
        });
        let share = match (block[4 + y % 4] >> (2 * (x % 4)) & 3, ends[0] > ends[1]) {
            (0, _) => 0.0,
            (1, _) => 1.0,
            (2, true) => 1.0 / 3.0,
            (3, true) => 2.0 / 3.0,
            (2, false) => 0.5,
            _ => return [0.0; 3],
        };
        std::array::from_fn(|i| a[i] + (b[i] - a[i]) * share)
    }
}

fn correlation(a: &[f64], b: &[f64]) -> f64 {
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    let (ma, mb) = (mean(a), mean(b));
    let sum = |f: &dyn Fn(f64, f64) -> f64| -> f64 {
        a.iter().zip(b).map(|(a, b)| f(a - ma, b - mb)).sum()
    };
    sum(&|a, b| a * b) / (sum(&|a, _| a * a) * sum(&|_, b| b * b)).sqrt()
}

/// The star map's picture lies on the ground as `Picture::uv` says, and the
/// ground has the picture's colours. On every body in the older planet format
/// the two agree best at that turn and not a quarter turn off, dry land only;
/// on Nyx I, whose colours are not read, the picture's shades follow the
/// coast. Every planet and moon has a picture. Averaged over a body the colours
/// are within 12 of 255 on 16 of 25; the other pictures are brighter, some with
/// clouds painted in.
fn colors(w: &World) -> Outcome {
    const POINTS: usize = 20_000;
    let ecosystems = Ecosystems::build(&w.assets)?;
    let bodies: Vec<&Body> = w.bodies().values().collect();
    let next = AtomicUsize::new(0);
    let found = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while let Some(body) = bodies.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let id = body.short_id();
                    let place = w.locations().get(&body.guid).expect("a body is a location");
                    let picture = Picture::read(&w.assets, place).expect("it reads");
                    let picture = picture.unwrap_or_else(|| panic!("{id} has no picture"));
                    let picture = Dxt1::new(&picture.texture).expect("DXT1");
                    let surface = Surface::read_with_ground_types(&w.assets, &ecosystems, body)
                        .expect("it reads");
                    let Some(surface) = surface else { continue };
                    let sea = surface.sea();
                    let (mut ground, mut shown) = (Vec::new(), vec![Vec::new(); 4]);
                    let (mut under, mut means) = (0, [[0.0; 3]; 2]);
                    for p in spread(POINTS) {
                        let wet = sea.is_some_and(|s| surface.height(p) < s.height);
                        under += usize::from(wet);
                        let uv = Picture::uv(p);
                        let turned = |k: usize| [(uv[0] + k as f64 / 4.0).fract(), uv[1]];
                        match surface.ground_type(p) {
                            Some(kind) if !wet => {
                                let color = kind.color.map(f64::from);
                                ground.extend(color);
                                for (k, shown) in shown.iter_mut().enumerate() {
                                    shown.extend(picture.at(turned(k)));
                                }
                                let there = picture.at(uv);
                                for c in 0..3 {
                                    means[0][c] += color[c];
                                    means[1][c] += there[c];
                                }
                            }
                            Some(_) => {}
                            None => {
                                ground.push(f64::from(u8::from(wet)));
                                for (k, shown) in shown.iter_mut().enumerate() {
                                    let [r, _, b] = picture.at(turned(k));
                                    shown.push(b - r);
                                }
                            }
                        }
                    }
                    let fits: Vec<f64> = (shown.iter()).map(|s| correlation(&ground, s)).collect();
                    let dry = (POINTS - under) as f64;
                    let means = means.map(|m| m.map(|c| c / dry));
                    let share = under as f64 / POINTS as f64;
                    let row = (id, fits, means, sea, share);
                    found.lock().expect("no panic holds it").push(row);
                }
            });
        }
    });
    let mut found = found.into_inner().expect("no panic holds it");
    found.sort_by_key(|row| row.0);
    let (mut out, mut wrong, mut near) = (String::new(), Vec::new(), 0);
    for (id, fits, means, sea, under) in &found {
        let off = (0..3).fold(0.0f64, |worst, c| {
            worst.max((means[0][c] - means[1][c]).abs())
        });
        near += usize::from(*id != "nyx1" && off < 12.0);
        if fits[1..].iter().any(|f| *f >= fits[0]) {
            wrong.push(*id);
        }
        out += &format!("\n      {id:10} fit {fits:.2?} colours {means:.0?} {sea:?} {under:.2}");
    }
    assert!(wrong.is_empty(), "turned otherwise: {wrong:?}{out}");
    assert_eq!(found.len(), 26, "{out}");
    assert!(near >= 14, "{near} average the same{out}");
    Ok(format!("{near} of 25 average the same{out}"))
}

/// Points spread evenly over a ball of radius 1.
fn spread(points: usize) -> impl Iterator<Item = [f64; 3]> {
    (0..points).map(move |i| {
        let z = 1.0 - (2.0 * i as f64 + 1.0) / points as f64;
        let (sin, cos) = (i as f64 * 2.399_963_229_728_653).sin_cos();
        let flat = (1.0 - z * z).sqrt();
        [cos * flat, sin * flat, z]
    })
}

/// The close-up textures each brush of a body names itself.
fn painted(assets: &AssetSource, body: &Body) -> HashMap<String, Vec<u64>> {
    let mut pak =
        Socpak::open(assets.read_data(&body.container).expect("a container")).expect("a socpak");
    let ale = (0..pak.len())
        .find(|&i| pak.name(i).is_some_and(|n| n.ends_with(".ale")))
        .expect("a planet document");
    let ale = pak.read(ale).expect("it reads");
    let json = chunks_of(&ale, 0x11).expect("chunks")[0];
    let json: serde_json::Value =
        serde_json::from_slice(json.strip_suffix(b"\0").unwrap_or(json)).expect("JSON");
    let brushes = json["data"]["General"]["brushes"].as_array();
    (brushes.expect("brushes").iter())
        .map(|b| {
            let layers = b["surfaceBrush"]["weightedLayerTextures"].as_array();
            let layers = (layers.into_iter().flatten()).filter_map(|l| l["layerIndex"].as_u64());
            (
                b["name"].as_str().unwrap_or_default().into(),
                layers.collect(),
            )
        })
        .collect()
}

/// The close-up texture at a point is one of those its brush lists, which the
/// library does not look at, but for borders, where the game draws the ground
/// by a smoother climate than it picks the brush by. All files can be read.
fn textures(w: &World) -> Outcome {
    let ecosystems = Ecosystems::build(&w.assets)?;
    let bodies: Vec<&Body> = w.bodies().values().collect();
    let next = AtomicUsize::new(0);
    let found = Mutex::new((Vec::new(), HashSet::new()));
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while let Some(body) = bodies.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let surface = Surface::read_with_ground_types(&w.assets, &ecosystems, body);
                    let Some(surface) = surface.expect("it reads") else {
                        continue;
                    };
                    let all = surface.ground_textures();
                    if all.is_empty() {
                        continue;
                    }
                    let own = painted(&w.assets, body);
                    let mut used = HashSet::from([0]);
                    let (mut listed, id) = (0, body.short_id());
                    for p in spread(5_000) {
                        let ground = surface.ground_type(p).expect("a kind of ground");
                        let brush = ground.brush.expect("a brush");
                        listed += usize::from(own[brush].contains(&(ground.texture as u64)));
                        used.insert(ground.texture);
                    }
                    let mut found = found.lock().expect("no panic holds it");
                    let share = listed as f64 / 5_000.0;
                    assert!(share > 0.8, "{id}: {share}");
                    (found.0).push(format!("{id} {} ({:.0} %)", used.len(), share * 100.0));
                    for i in used {
                        let GroundTexture {
                            color,
                            normal,
                            height,
                            relief,
                            ..
                        } = all[i].clone();
                        found.1.extend([color, normal, height, relief]);
                    }
                }
            });
        }
    });
    let (mut on, files) = found.into_inner().expect("no panic holds it");
    on.sort();
    assert_eq!(on.len(), 25, "{on:?}");
    let files: Vec<String> = files.into_iter().collect();
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let texture = Texture::read(&w.assets, file);
                    let texture = texture.unwrap_or_else(|e| panic!("{file}: {e}"));
                    assert!(texture.width() >= 256, "{file}");
                }
            });
        }
    });
    Ok(format!("{} files; {}", files.len(), on.join(", ")))
}

/// What the ground looks like close up in photographs of Pyro II, at body-frame
/// positions a few metres apart (LIVE 5.0, 2026-12-27).
const PHOTOGRAPHED: &[([f64; 3], &str)] = &[
    ([-477894.1, 229574.8, -9753.5], "rippled"),
    ([-477887.1, 229587.4, -9755.2], "rippled"),
    ([-477923.2, 229540.3, -9715.7], "bumpy"),
    ([-477941.7, 229516.0, -9726.5], "rippled"),
    ([-477942.2, 229515.8, -9724.6], "rippled"),
    ([-477939.7, 229520.9, -9722.5], "cracked"),
    ([-477940.9, 229519.0, -9722.0], "cracked"),
    ([-477939.8, 229521.1, -9721.6], "cracked"),
    ([-477940.0, 229521.2, -9720.2], "cracked"),
    ([-477970.4, 229470.2, -9768.3], "cracked"),
    ([-477969.5, 229471.2, -9767.7], "cracked"),
    ([-477975.9, 229459.6, -9782.3], "rippled"),
    ([-477975.0, 229459.9, -9783.6], "rippled"),
    ([-477971.7, 229462.1, -9785.1], "rippled"),
    // A patch about a metre wide, and around it.
    ([-477991.45, 229435.15, -9812.1], "rippled"),
    ([-477991.2, 229435.7, -9811.0], "cracked"),
    ([-477991.7, 229434.6, -9813.3], "cracked"),
    ([-477992.6, 229434.2, -9811.9], "cracked"),
];

/// The close-up texture is the one the game draws.
fn photographs(w: &World) -> Outcome {
    let ecosystems = Ecosystems::build(&w.assets)?;
    let surface = Surface::read_with_ground_types(&w.assets, &ecosystems, body(w, "pyro2")?)?;
    let surface = surface.ok_or("no terrain")?;
    for (position, kind) in PHOTOGRAPHED {
        let ground = surface.ground_type(*position).ok_or("no kind of ground")?;
        let file = &surface.ground_textures()[ground.texture].color;
        assert!(file.contains(kind), "{file} for {kind} at {position:?}");
    }
    Ok(format!("{} spots", PHOTOGRAPHED.len()))
}

/// Every system has a sun, and in the light of Pyro's the ground of Pyro II has
/// the hue it has in three photographs, with nothing set but the exposure. In
/// white light it has not.
fn suns(w: &World) -> Outcome {
    /// The ground, and what it looks like in the photograph, sRGB.
    const SEEN: [([f64; 3], [f64; 3]); 3] = [
        ([-477_939.6, 229_521.4, -9_721.7], [157.0, 58.0, 41.0]),
        ([-477_969.5, 229_471.2, -9_767.7], [152.0, 56.0, 39.0]),
        ([-477_992.6, 229_434.2, -9_811.9], [161.0, 59.0, 41.0]),
    ];
    /// To the sun at that time, in the body's frame.
    const TO_SUN: [f64; 3] = [-0.533, 0.846, 0.0];
    let suns = Suns::build(&w.assets, w.bodies())?;
    let systems: HashSet<_> = w.bodies().values().filter_map(|b| b.system).collect();
    assert_eq!(suns.len(), systems.len());
    let mut out: Vec<String> = Vec::new();
    for body in w.bodies().values() {
        let sun = body.system.and_then(|s| suns.get(&s)).ok_or("no sun")?;
        let far = length([0, 1, 2].map(|i| sun.position[i] - body.position[i]));
        assert!(far > 5.0 * sun.radius, "{}: {far} m", body.short_id());
        if ["stanton1", "pyro1", "nyx1"].contains(&body.short_id()) {
            let far = far / 1e9;
            out.push(format!(
                "{} {:?} at {far:.2} million km",
                body.short_id(),
                sun.color
            ));
        }
    }

    let linear = |c: f64| ((c / 255.0 + 0.055) / 1.055).powf(2.4);
    let srgb = |l: f64| (1.055 * l.powf(1.0 / 2.4) - 0.055) * 255.0;
    let body = body(w, "pyro2")?;
    let sun = body.system.and_then(|s| suns.get(&s)).ok_or("no sun")?;
    let air = Air::read(&w.assets, body)?.ok_or("no air")?;
    let filters = ColorFilters::read(&w.assets, &body.container)?;
    let ecosystems = Ecosystems::build(&w.assets)?;
    let surface = Surface::read_with_ground_types(&w.assets, &ecosystems, body)?;
    let surface = surface.ok_or("no terrain")?;
    for (at, seen) in SEEN {
        let ground = surface.ground_type(at).ok_or("no kind of ground")?.color;
        let above = [0, 1, 2].map(|i| at[i] + TO_SUN[i] * 300_000.0);
        let through = air.transmittance(above, at);
        let filter = filters.at(at).ok_or("no filter")?;
        let off = |sun: [u8; 3]| {
            let lit =
                [0, 1, 2].map(|i| linear(ground[i].into()) * linear(sun[i].into()) * through[i]);
            let exposure = linear(seen[0]) / lit[0];
            let looks = filter.apply(lit.map(|c| c * exposure)).map(srgb);
            (looks[1] - seen[1]).abs().max((looks[2] - seen[2]).abs())
        };
        let (own, white) = (off(sun.color), off([255; 3]));
        assert!(own < 12.0 && white > 15.0, "{own} {white}");
        out.push(format!("off by {own:.0} of 255, in white light {white:.0}"));
    }
    Ok(out.join(", "))
}

/// Every body has colour filters that read. On the ground another entry holds
/// than far out; it leaves grey close to grey, and brighter light brighter.
fn color_filters(w: &World) -> Outcome {
    let mut out = String::new();
    let mut bodies: Vec<&Body> = w.bodies().values().collect();
    bodies.sort_by_key(|b| b.short_id());
    for body in bodies {
        let id = body.short_id();
        let filters = ColorFilters::read(&w.assets, &body.container)?;
        let ground = filters.at([0.0, 0.0, body.radius + 100.0]);
        let orbit = filters.at([0.0, 0.0, body.radius * 1.5]);
        let Some(ground) = ground else {
            out += &format!("\n      {id:10} none of {}", filters.iter().count());
            continue;
        };
        let mut before = 0.0;
        for light in [0.01, 0.05, 0.18, 0.5, 1.0, 4.0] {
            let seen = ground.apply([light; 3]);
            let mean = seen.iter().sum::<f64>() / 3.0;
            assert!(mean > before, "{id}: {light} looks like {seen:?}");
            before = mean;
        }
        let grey = ground.apply([0.18; 3]);
        assert!(
            grey.iter().all(|c| (0.08..0.4).contains(c)),
            "{id}: {grey:?}"
        );
        out += &format!(
            "\n      {id:10} {:42} grey {grey:.3?}, far out {:.3?}",
            ground.file.rsplit(['/', '\\']).next().unwrap_or_default(),
            orbit.map(|f| f.apply([0.18; 3])).unwrap_or_default(),
        );
    }
    Ok(out)
}

/// Every body has air that reads, also those without ground. The map of the
/// ground fog follows the terrain, though neither knows of the other: over a
/// body its height above the ground varies less than with the map turned by a
/// quarter. On Hurston and eight more the fog reaches as high over the ground as
/// the least of its levels says, to 100 m; on the other
/// five it is off by more, from 160 m to 900 m.
fn air(w: &World) -> Outcome {
    const POINTS: usize = 5_000;
    let ecosystems = Ecosystems::build(&w.assets)?;
    let bodies: Vec<&Body> = w.bodies().values().collect();
    let next = AtomicUsize::new(0);
    let found = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while let Some(body) = bodies.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let id = body.short_id();
                    let air = Air::read(&w.assets, body);
                    let Some(air) = air.unwrap_or_else(|e| panic!("{id}: {e}")) else {
                        found.lock().expect("no panic holds it").push((id, None));
                        continue;
                    };
                    // Over 5 km, 2 m over ground at the radius.
                    let r = air.radius + 2.0;
                    let clear = air.transmittance([r, 0.0, 0.0], [r, 5000.0, 0.0]);
                    assert!(
                        clear.iter().all(|c| (0.0..=1.0).contains(c)),
                        "{id}: {clear:?}"
                    );
                    let surface = Surface::read(&w.assets, &ecosystems, body).expect("it reads");
                    let fits = air.fog.as_ref().zip(surface).map(|(fog, surface)| {
                        let points: Vec<_> = spread(POINTS).collect();
                        let off = |turned: bool| {
                            let mut off: Vec<f64> = (points.iter())
                                .map(|&[x, y, z]| {
                                    let at = if turned { [-y, x, z] } else { [x, y, z] };
                                    fog.level(at)[0] - surface.bare_height([x, y, z])
                                })
                                .collect();
                            off.sort_by(f64::total_cmp);
                            // The middle, and how far apart the quarters are.
                            [off[POINTS / 2], off[POINTS * 3 / 4] - off[POINTS / 4]]
                        };
                        (fog.levels[0], off(false), off(true))
                    });
                    let row = (id, Some((clear, fits)));
                    found.lock().expect("no panic holds it").push(row);
                }
            });
        }
    });
    let mut found = found.into_inner().expect("no panic holds it");
    found.sort_by_key(|row| row.0);
    let mut out = String::new();
    let mut near = 0;
    for (id, row) in &found {
        if let Some((_, Some((least, [over, apart], [_, turned])))) = row {
            assert!(apart < turned, "{id}: {apart} {turned}");
            near += usize::from((over - least).abs() < 100.0);
        }
        out += &match row {
            None => format!("\n      {id:10} no document"),
            Some((clear, None)) => format!("\n      {id:10} {clear:.2?}"),
            Some((clear, Some((least, [over, apart], [_, turned])))) => {
                format!(
                    "\n      {id:10} {clear:.2?} fog {over:.0} m over ground of {least:.0}, \
                     within {apart:.0}, turned {turned:.0}"
                )
            }
        };
    }
    assert!(near >= 9, "{near}: {out}");
    Ok(out)
}

/// Air density by km over the radius, kg/m³, as the game reported it in
/// flight (LIVE 5.0, 2026-12-27).
const DENSITIES: &[(&str, &[(f64, f64)])] = &[
    (
        "pyro2",
        &[
            (2.0, 0.6105),
            (6.0, 0.3891),
            (10.0, 0.2859),
            (16.0, 0.1891),
            (22.0, 0.1067),
            (28.0, 0.0270),
        ],
    ),
    (
        "pyro3",
        &[
            (10.0, 0.5704),
            (14.0, 0.4707),
            (18.0, 0.3991),
            (24.0, 0.3085),
        ],
    ),
    (
        "pyro6",
        &[
            (2.0, 2.3220),
            (4.0, 1.8502),
            (8.0, 1.3444),
            (14.0, 0.9292),
            (20.0, 0.6062),
            (26.0, 0.3029),
            (30.0, 0.1003),
        ],
    ),
    (
        "stanton1",
        &[(2.0, 0.8217), (6.0, 0.6575), (10.0, 0.5445), (16.0, 0.4332)],
    ),
];

/// The same over Nyx I, where the game has less than the rule.
const NYX_DENSITIES: &[(f64, f64)] = &[
    (0.0, 1.2172),
    (10.0, 0.3874),
    (20.0, 0.1210),
    (40.0, 0.0118),
];

/// How dense the air is, against what the game reported on five planets; and
/// every body has air that thins with height. The share of the pressure that
/// falls evenly is still the entity class's own.
fn air_density(w: &World) -> Outcome {
    let class = "091a3431-4336-4724-b520-ea422ddb3382".parse()?;
    let record = w.datacore.db().record(&class).ok_or("no planet class")?;
    let share = (record.as_instance().get_array("Components"))
        .ok_or("a planet without components")?
        .filter_map(|c| match c {
            Value::StrongPointer(Some(r)) | Value::ClassRef(r) => {
                Some(w.datacore.db().instance(r.struct_index, r.instance_index))
            }
            _ => None,
        })
        .find_map(|c| {
            c.get_instance("Atmosphere")?
                .get_f64("PressureLinearFalloffInterpolation")
        });
    assert_eq!(share, Some(0.5), "the class has another linear share");

    let ecosystems = Ecosystems::build(&w.assets)?;
    let read = |body: &Body| AirDensity::read(&w.assets, w.datacore.records(), &ecosystems, body);
    let mut worst = 0.0f64;
    for (id, seen) in DENSITIES {
        let air = read(body(w, id)?)?.ok_or("no air")?;
        for (km, seen) in *seen {
            let got = air.at(km * 1000.0);
            assert!(
                (got - seen).abs() < 0.021,
                "{id} {km} km: {got}, not {seen}"
            );
            worst = worst.max((got - seen).abs());
        }
    }
    let nyx = read(body(w, "nyx1")?)?.ok_or("no air")?;
    for (km, seen) in NYX_DENSITIES {
        let share = seen / nyx.at(km * 1000.0);
        assert!((0.82..0.88).contains(&share), "nyx1 {km} km: {share}");
    }

    let mut out = format!("within {worst:.3} kg/m³ on four planets; at the radius:");
    let mut bodies: Vec<&Body> = w.bodies().values().collect();
    bodies.sort_by_key(|b| b.short_id());
    for body in bodies {
        let id = body.short_id();
        let Some(air) = read(body)? else {
            out += &format!(" {id} none,");
            continue;
        };
        assert_eq!(Some(air.top), body.atmosphere_height, "{id}");
        let falls = (0..=20).map(|i| air.at(air.zero + air.top * f64::from(i) / 20.0));
        assert!(falls.is_sorted_by(|a, b| a > b), "{id}: {air:?}");
        out += &format!(" {id} {:.3} from {:.0} m,", air.at(0.0), air.zero);
    }
    Ok(out)
}
