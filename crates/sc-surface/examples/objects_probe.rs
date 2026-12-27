//! Every large rock and plant around a place, one per line:
//! `OBJECTS="pyro6 -185533.4 210611.3 -59607.8 150" just probes objects_probe`.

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
    let [x, y, z, distance] = numbers[..] else {
        return Err("a body, three coordinates and a distance".into());
    };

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
    for o in objects {
        let numbers = [o.position, o.axes[0], o.axes[1], o.axes[2]].concat();
        let numbers: Vec<String> = numbers.iter().map(|n| format!("{n:.4}")).collect();
        let (model, level) = (&o.recipe.model, o.recipe.level);
        println!("{model}\t{level}\t{:.4}\t{}", o.scale, numbers.join("\t"));
    }
    Ok(())
}
