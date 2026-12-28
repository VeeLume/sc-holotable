//! Every rock, plant and piece of ground cover around a place, one per line:
//! `OBJECTS="pyro6 -185533.4 210611.3 -59607.8 150" just probes objects_probe`.
//! A second distance, if given, is that of the ground cover.

use std::time::Instant;

use sc_extract::{AssetConfig, AssetData, AssetSource, Datacore, RecordCollection};
use sc_locations::{Bodies, Locations};
use sc_surface::{Ecosystems, ObjectPresets, Surface};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let asked = std::env::var("OBJECTS")
        .unwrap_or_else(|_| "pyro6 -185533.4 210611.3 -59607.8 150".to_string());
    let words: Vec<&str> = asked.split_whitespace().collect();
    let numbers = (words[1..].iter())
        .map(|w| w.parse::<f64>())
        .collect::<Result<Vec<_>, _>>()?;
    let [x, y, z, distance] = numbers[..4] else {
        return Err("a body, three coordinates and a distance".into());
    };
    let near = numbers.get(4).copied().unwrap_or(distance);

    let install = sc_discovery::discover_primary()?;
    let assets = AssetSource::from_install(&install)?;
    let data = AssetData::extract(&assets, &AssetConfig::standard())?;
    let datacore = Datacore::parse(&assets, &data)?;
    let bodies = Bodies::build(&assets, &Locations::build(datacore.records()))?;
    let ecosystems = Ecosystems::build(&assets)?;
    let start = Instant::now();
    let presets = ObjectPresets::build(&assets)?;
    eprintln!("{} presets in {:.1?}", presets.len(), start.elapsed());
    let body = (bodies.values())
        .find(|b| b.short_id() == words[0])
        .ok_or("no such body")?;
    let surface =
        Surface::read_with_ground_types(&assets, &ecosystems, body)?.ok_or("no ground")?;
    let start = Instant::now();
    let objects: Vec<_> = (surface.objects(&presets, [x, y, z], distance, 0))
        .ok_or("no objects known")?
        .collect();
    eprintln!("{} objects in {:.1?}", objects.len(), start.elapsed());
    let start = Instant::now();
    let cover: Vec<_> = (surface.ground_cover(&presets, [x, y, z], near))
        .ok_or("no ground cover known")?
        .collect();
    eprintln!("{} of ground cover in {:.1?}", cover.len(), start.elapsed());
    let print = |model: &str, level: &str, scale: f64, place: [[f64; 3]; 4]| {
        let numbers: Vec<String> = (place.iter().flatten())
            .map(|n| format!("{n:.4}"))
            .collect();
        println!("{model}\t{level}\t{scale:.4}\t{}", numbers.join("\t"));
    };
    for o in objects {
        let [x, y, z] = o.axes;
        let level = o.recipe.level.to_string();
        print(&o.recipe.model, &level, o.scale, [o.position, x, y, z]);
    }
    for o in cover {
        let [x, y, z] = o.axes;
        print(&o.recipe.model, "cover", o.scale, [o.position, x, y, z]);
    }
    Ok(())
}
