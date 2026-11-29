//! Where a pilot's eye sits, from data alone: the seat's actor bone in its
//! seated pose, plus the character's `HeadCam` bone in the seat's flying
//! idle.
//!
//! The chain: the seat record's `SCItemSeatParams` names the bone the actor
//! attaches to (`actorAttachment.boneName`) and its control template
//! (`ctrl_DualStick_pedals`). The player's `playerAnims.adb` routes the
//! `SeatState` fragment to `Players/Seats/SCItemSeat_Master_HumanAnims.adb`,
//! which picks a sub-database by the seat's `mannequinClassTag` and falls
//! back to `SCItemSeat_SeatState_HumanAnims.adb`. There the untagged
//! `SeatState` option tagged with the control template plays the idle
//! (`cockpit_dualstick_n_idle_sq_01`), named through the skeleton's
//! `.chrparams` wildcard (`*` = every `.caf` under its `#filepath`, by file
//! stem). The first-person camera is the `HeadCam` bone: the first-person
//! camera view hashes `"HeadCam"` as its joint (`HudCam` and `HelmetCam`
//! sit on it). `CSCActorView::UpdateView` then pulls the camera along its
//! forward axis by a function of the FOV ([`fov_pull`]).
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
//! fragments this probe does not follow. The idle loops move `HeadCam` by
//! at most ±1.5 mm.
//!
//! Head stabilisation adds no offset at rest (LIVE 4.10 executable). Each
//! seat idle's `EyeStabilization1P` 0.5 and the default head weight 1.0
//! (`HeadStabilization1P` only on enter/exit fragments) feed CryAnimation's
//! first-person aim adjust (`DirectionalIK_Definition`: `HeadCam`, four neck
//! and four spine joints). Eye stabilisation only rotates `HeadCam` (roll
//! out). The neck and spine rotate by the angle between the camera's +Y and
//! its target, which is ~0 here (the "HeadCam forward in ship" line). The
//! `Head_LowPass` channel and the G-stress offset on it go through a
//! critically damped follow that settles on the animated value.
//!
//! ```bash
//! cargo run -p sc-vehicles --release --example hud_eye_probe [-- SHIP_RECORD_NAME [female|male]]
//! ```

use std::collections::HashMap;

use sc_extract::generated::DataForgeComponentParamsPtr;
use sc_extract::object_container::{self, XmlNode};
use sc_extract::{
    AnimationClips, AssetConfig, AssetData, AssetSource, ChrParams, Datacore, Guid, MeshGeometry,
    Pose, RecordCollection, Skeleton,
};
use sc_items::Items;
use sc_items_visuals::Visuals;
use sc_vehicles::{GeometryPaths, HullGeometry, PortContainers, Vehicles, apply, mul};

const PLAYER_ADB: &str = "Animations/Mannequin/ADB/playerAnims.adb";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let install = sc_discovery::discover_primary()?;
    let assets = AssetSource::from_install(&install)?;
    let data = AssetData::extract(&assets, &AssetConfig::standard())?;
    let datacore = Datacore::parse(&assets, &data)?;
    let items = Items::build(datacore.records());
    let containers = PortContainers::build(&datacore, &assets);
    let vehicles = Vehicles::build(&datacore, &items, &containers, &assets);
    let visuals = Visuals::build(&datacore, &items);
    let paths = GeometryPaths::build(&datacore);
    let store = datacore.records();
    let names: HashMap<Guid, String> = datacore
        .db()
        .all_records()
        .filter(|r| r.type_name() == Some("EntityClassDefinition"))
        .filter_map(|r| Some((r.id(), r.name()?.rsplit('.').next()?.to_string())))
        .collect();
    let mut args = std::env::args().skip(1);
    let ship_name = args.next().unwrap_or_else(|| "DRAK_Golem".into());
    let sex = args.next().unwrap_or_else(|| "female".into());
    let (skeleton_path, clip_root) = match sex.as_str() {
        "male" => (
            "objects/characters/human/male_v7/export/bhm_skeleton_v7.chr",
            "animations/characters/human/male_v7/",
        ),
        _ => (
            "objects/characters/human/female_v2/export/bhf_skeleton_v2.chr",
            "animations/characters/human/female_v2/",
        ),
    };
    // A probe's label lookup, not a join.
    let (_, ship) = vehicles
        .iter()
        .find(|(g, _)| names.get(g) == Some(&ship_name))
        .ok_or("no ship")?;
    let hull = HullGeometry::read(&assets, ship, &ship.stock, &vehicles, &visuals, &paths)
        .ok_or("no hull")?;
    let skeleton = Skeleton::read(&assets, skeleton_path)?;
    let head_cam = skeleton
        .bones
        .iter()
        .position(|b| b.name == "HeadCam")
        .ok_or("no HeadCam")?;

    for p in &hull.placements {
        // The seat record's actor attachment and control template.
        let Some(ecd) = store
            .records
            .multi_feature
            .entity_class_definition
            .get(&p.item)
            .and_then(|h| h.get(&store.pools))
        else {
            continue;
        };
        let Some(seat) = ecd.components.iter().find_map(|c| match c {
            DataForgeComponentParamsPtr::SCItemSeatParams(h) => h.get(&store.pools),
            _ => None,
        }) else {
            continue;
        };
        let Some(bone) = seat
            .actor_attachment
            .and_then(|a| a.get(&store.pools))
            .map(|a| a.bone_name.clone())
            .filter(|b| !b.is_empty())
        else {
            continue;
        };
        let template = seat.control_template.clone();
        let class_tag = ecd
            .components
            .iter()
            .find_map(|c| match c {
                DataForgeComponentParamsPtr::SAttachableComponentParams(h) => h.get(&store.pools),
                _ => None,
            })
            .and_then(|a| a.attach_def)
            .and_then(|d| d.get(&store.pools))
            .and_then(|d| d.mannequin_tags)
            .and_then(|t| t.get(&store.pools))
            .map(|t| t.mannequin_class_tag.clone())
            .unwrap_or_default();

        // The seat bone, in the seat's seated pose.
        let Some(geometry) = paths.get(&p.item) else {
            continue;
        };
        let mut mesh = MeshGeometry::read(&assets, geometry)?;
        if let Some((clip, frame)) = seated_pose(&assets, &visuals, &p.item, geometry) {
            let posed = clip.pose_nodes(&mesh.nodes, frame);
            for (n, t) in mesh.nodes.iter_mut().zip(posed) {
                n.transform = t;
            }
        }
        let Some(mut i) = mesh
            .nodes
            .iter()
            .position(|n| n.name.eq_ignore_ascii_case(&bone))
        else {
            println!("{}: no node {bone}", p.path);
            continue;
        };
        let mut local = mesh.nodes[i].transform;
        while let Some(parent) = mesh.nodes[i].parent {
            local = mul(&mesh.nodes[parent].transform, &local);
            i = parent;
        }
        let seat_bone = mul(&p.transform, &local);

        // The idle the player plays in this seat.
        let fragments = seat_state_fragments(&assets, PLAYER_ADB, &class_tag)?;
        let Some(idle) = fragments
            .iter()
            .find(|(tags, frag_tags, _)| {
                tags.is_empty() && frag_tags.eq_ignore_ascii_case(&template)
            })
            .and_then(|(_, _, clips)| clips.first().cloned())
        else {
            println!("{}: no SeatState fragment {template}", p.path);
            continue;
        };
        let wanted = format!("/{}.caf", idle.to_ascii_lowercase());
        let Some(entry) = assets
            .find(|path| {
                let l = path.to_ascii_lowercase().replace('\\', "/");
                l.contains(clip_root) && l.ends_with(&wanted)
            })
            .next()
        else {
            println!("{}: {idle} not under {clip_root}", p.path);
            continue;
        };
        let clip_path = entry.name.to_string();
        let clip = AnimationClips::read(&assets, &clip_path)?
            .clips
            .into_iter()
            .next()
            .ok_or("empty clip")?;
        let mut pose = Pose::new(&skeleton);
        pose.apply(&clip, 0.0, 1.0);
        let cam_q = pose.model_space()[head_cam].rotation;
        let cam_forward = {
            let f = rotate(cam_q, [0.0, 1.0, 0.0]);
            let a = apply(&seat_bone, f);
            let o = apply(&seat_bone, [0.0; 3]);
            [a[0] - o[0], a[1] - o[1], a[2] - o[2]]
        };
        println!(
            "  HeadCam forward in ship [{:.4} {:.4} {:.4}]",
            cam_forward[0], cam_forward[1], cam_forward[2]
        );
        let mut eyes = Vec::new();
        for f in 0..=clip.last_frame() {
            pose.reset();
            pose.apply(&clip, f32::from(f), 1.0);
            eyes.push(pose.model_space()[head_cam].position);
        }
        let n = eyes.len() as f32;
        let mean: [f32; 3] = std::array::from_fn(|k| eyes.iter().map(|e| e[k]).sum::<f32>() / n);
        let spread: [f32; 3] = std::array::from_fn(|k| {
            let (lo, hi) = eyes.iter().fold((f32::MAX, f32::MIN), |(lo, hi), e| {
                (lo.min(e[k]), hi.max(e[k]))
            });
            (hi - lo) / 2.0
        });
        let eye = apply(&seat_bone, mean);
        let bone_at = apply(&seat_bone, [0.0; 3]);
        println!(
            "{} ({}): bone {bone} at [{:.3} {:.3} {:.3}], control {template}, class tag '{class_tag}'",
            p.path,
            names.get(&p.item).map(String::as_str).unwrap_or("?"),
            bone_at[0],
            bone_at[1],
            bone_at[2]
        );
        println!(
            "  idle {clip_path} ({} frames): HeadCam rel. bone [{:.3} {:.3} {:.3}] ±[{:.4} {:.4} {:.4}] → eye [{:.3} {:.3} {:.3}] ({sex})",
            eyes.len(),
            mean[0],
            mean[1],
            mean[2],
            spread[0],
            spread[1],
            spread[2],
            eye[0],
            eye[1],
            eye[2]
        );
        // The camera: HeadCam pulled along the view's forward axis by FOV.
        let forward = {
            let f = apply(&seat_bone, [0.0, 1.0, 0.0]);
            [f[0] - bone_at[0], f[1] - bone_at[1], f[2] - bone_at[2]]
        };
        let up = {
            let u = apply(&seat_bone, [0.0, 0.0, 1.0]);
            [u[0] - bone_at[0], u[1] - bone_at[1], u[2] - bone_at[2]]
        };
        println!(
            "  seat bone forward [{:.4} {:.4} {:.4}] up [{:.4} {:.4} {:.4}]",
            forward[0], forward[1], forward[2], up[0], up[1], up[2]
        );
        for fov in [60.0f32, 84.0] {
            let d = fov_pull(fov);
            println!(
                "  camera at vertical FOV {fov}: pull {:+.4} m → [{:.3} {:.3} {:.3}]",
                d,
                eye[0] + forward[0] * d,
                eye[1] + forward[1] * d,
                eye[2] + forward[2] * d
            );
        }
    }
    Ok(())
}

/// `CSCActorView::UpdateView` (LIVE 4.10, @0x144f74c80) moves the camera
/// along its forward axis by `k/2 · (1/tan 32.5° − 1/tan(v/2))`, `k` =
/// 0.05058, `v` = the vertical FOV in degrees (floored at 0.9 × a
/// `FOVGlobalSettings` field, below any pilot seat's FOV): 4 mm back at 60°,
/// 11.6 mm forward at 84°. Constants read from the executable.
fn fov_pull(v: f32) -> f32 {
    const K: f32 = 0.05058;
    const REFERENCE_HALF_ANGLE: f32 = 32.5;
    K / 2.0 * (1.0 / REFERENCE_HALF_ANGLE.to_radians().tan() - 1.0 / (v / 2.0).to_radians().tan())
}

/// `v` rotated by the unit quaternion `q` (`x, y, z, w`).
fn rotate(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let [x, y, z, w] = q;
    let t = [
        2.0 * (y * v[2] - z * v[1]),
        2.0 * (z * v[0] - x * v[2]),
        2.0 * (x * v[1] - y * v[0]),
    ];
    [
        v[0] + w * t[0] + (y * t[2] - z * t[1]),
        v[1] + w * t[1] + (z * t[0] - x * t[2]),
        v[2] + w * t[2] + (x * t[1] - y * t[0]),
    ]
}

/// Every `SeatState` fragment reachable from `adb` through its sub-databases
/// (untagged ones, or tagged with the seat's class tag): `(Tags, FragTags,
/// first layer's clips)`. Mannequin routes by these strings; there is no
/// typed path.
fn seat_state_fragments(
    assets: &AssetSource,
    adb: &str,
    class_tag: &str,
) -> Result<Vec<SeatFragment>, Box<dyn std::error::Error>> {
    let root = object_container::decode(&assets.read_data(adb)?)?.ok_or("empty adb")?;
    let mut out = Vec::new();
    for list in root.children_named("FragmentList") {
        for f in list
            .children_named("SeatState")
            .flat_map(|s| s.children_named("Fragment"))
        {
            out.push(fragment(f));
        }
    }
    for sub in root.find_all("SubADB") {
        let tags = sub.attr("Tags").unwrap_or_default();
        let routes_seat_state = sub.children.is_empty()
            || sub
                .children_named("FragmentID")
                .any(|f| f.attr("Name") == Some("SeatState"));
        if routes_seat_state
            && (tags.is_empty() || tags.eq_ignore_ascii_case(class_tag))
            && let Some(file) = sub.attr("File")
        {
            // A tagged sub-database overrides the fallback: list it first.
            let mut inner = seat_state_fragments(assets, file, class_tag)?;
            if tags.is_empty() {
                out.append(&mut inner);
            } else {
                inner.append(&mut out);
                out = inner;
            }
        }
    }
    Ok(out)
}

/// `(Tags, FragTags, first layer's clips)` of one `SeatState` option.
type SeatFragment = (String, String, Vec<String>);

fn fragment(f: &XmlNode) -> SeatFragment {
    let clips = f
        .children_named("AnimLayer")
        .next()
        .map(|l| {
            l.children_named("Animation")
                .filter_map(|a| a.attr("name").map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    (
        f.attr("Tags").unwrap_or_default().to_string(),
        f.attr("FragTags").unwrap_or_default().to_string(),
        clips,
    )
}

/// The end of the seat's own `SeatState` `Retract` clip (as `HullGeometry`).
fn seated_pose(
    assets: &AssetSource,
    visuals: &Visuals,
    item: &Guid,
    geometry: &str,
) -> Option<(sc_extract::AnimationClip, f32)> {
    use sc_extract::AnimationDatabase;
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
