//! `sc-mining`.

use sc_extract::{Guid, RecordCollection};
use sc_mining::{Compositions, Elements, QualityRoll, RockSeed};
use sc_resources::{Quality, Resources};

use crate::world::World;
use crate::{Check, Outcome};

pub const CHECKS: &[Check] = &[("mining::scanned_surface_rocks", scanned_surface_rocks)];

/// One scanned rock: its index in the deposit, and each entry's percentage in
/// hundredths (the scanner cuts, it does not round) with its quality.
type Scan = (u32, &'static [(u32, u16)]);

/// Rocks scanned near Sunset Mesa on Pyro II (LIVE 5.0, 2026-12-27) are the
/// ones the library rolls for their place: the tin deposit at point seed
/// 1450415381, all four rocks, and eight of the glacosite deposit at
/// 1307337004. Holds as long as the game keeps the two compositions, the
/// quality curves and the quality steps of 5.0.
fn scanned_surface_rocks(w: &World) -> Outcome {
    // The shard's entity id for the planet.
    const PLANET: u64 = 990_425_190_437;
    const TIN: &[Scan] = &[
        (0, &[(1030, 704), (4547, 340), (585, 593)]),
        (1, &[(1294, 664), (2527, 340), (834, 593)]),
        (2, &[(1236, 537), (7333, 340), (908, 593)]),
        (3, &[(1368, 664), (2678, 340), (660, 593)]),
    ];
    const GLACOSITE: &[Scan] = &[
        (0, &[(7924, 360)]),
        (2, &[(8614, 567)]),
        (4, &[(6184, 724)]),
        (8, &[(6681, 360)]),
        (13, &[(5451, 360)]),
        (17, &[(6528, 360)]),
        (18, &[(7556, 567)]),
        (19, &[(5912, 360)]),
    ];
    let resources = Resources::build(w.datacore.records());
    let catalog = Quality::build(w.datacore.records());
    let elements = Elements::build(&w.datacore, &resources);
    let compositions = Compositions::build(&w.datacore);
    let planet = (w.bodies().values())
        .find(|b| b.short_id() == "pyro2")
        .ok_or("no Pyro II")?;
    let locations = QualityRoll::locations_at(w.locations(), &planet.guid);
    let quality = QualityRoll {
        elements: &elements,
        resources: &resources,
        catalog: &catalog,
        locations: &locations,
    };
    let (mut rocks, mut entries) = (0, 0);
    for (composition, point, scans) in [
        ("64799ef4-d78d-4828-b039-73ffcf7470a4", 1_450_415_381, TIN),
        (
            "841a9a3e-cce6-4144-b22c-b0445579fa47",
            1_307_337_004,
            GLACOSITE,
        ),
    ] {
        let guid: Guid = composition.parse()?;
        let composition = compositions.get(&guid).ok_or("no such composition")?;
        for &(index, want) in scans {
            let rolled: Vec<(u32, u16)> = composition
                .roll_rock(RockSeed::on_surface(point, index, PLANET), &quality)
                .iter()
                .map(|e| ((e.fraction * 10_000.0) as u32, e.quality.unwrap_or(0)))
                .collect();
            assert_eq!(rolled, want, "{} rock {index}", w.name(&guid));
            rocks += 1;
            entries += want.len();
        }
    }
    Ok(format!("{rocks} rocks, {entries} contents and qualities"))
}
