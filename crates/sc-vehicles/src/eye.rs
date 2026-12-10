//! Where a seated player's first-person camera sits, from data.
//!
//! The chain, for one seat ([`Pilot::eye`]):
//!
//! 1. The seat's [`Seat`](sc_items_visuals::Seat): its control template
//!    (`ctrl_DualStick_pedals`) and Mannequin class tag, and its actor bone,
//!    whose frame in the seated pose is [`Placement::sit`].
//! 2. The player's Mannequin database ([`Pilot::PLAYER_ANIMATIONS`], the
//!    `Actor` record's `animDatabase3P`) routes the `SeatState` fragment
//!    through `Players/Seats/SCItemSeat_Master_HumanAnims.adb`, which picks a
//!    seat's own database by its class tag and falls back to
//!    `SCItemSeat_SeatState_HumanAnims.adb`. The untagged `SeatState` option
//!    tagged with the control template plays the seat's idle
//!    (`cockpit_dualstick_n_idle_sq_01`).
//! 3. The skeleton's `.chrparams` wildcard names the idle's `.caf`
//!    ([`ChrParams::wildcard_clips`]). Posed with it, the skeleton's
//!    `HeadCam` bone is the first-person camera (the first-person camera
//!    view hashes `"HeadCam"` as its joint, LIVE 4.10 executable).
//! 4. The eye is `HeadCam`, averaged over the idle, in the sit frame. The
//!    camera then moves along its view by a function of the vertical FOV
//!    ([`Eye::at_fov`], `CSCActorView::UpdateView`).
//!
//! Mannequin routes by tag strings and names clips by string; no typed
//! path exists from a seat record to its clip, so these joins match
//! strings, each within the one file that defines them.
//!
//! LIVE 4.10, female body, against `r_DisplayInfo` (which rounds to 1 cm),
//! data − measured at FOV 60, forward / up: GAMA Hyun +2.2 / +0.1 cm, DRAK
//! Golem +2.6 / −0.7 cm, ARGO MOTH +1.9 / −0.7 cm, RSI Constellation Mk5
//! +5.1 / +2.6 cm (`hud_eye_probe`). The forward excess is not explained:
//! head and eye stabilisation add no offset at rest, the look poses are
//! neutral at centre. On a 0.7 m HUD card 2 cm forward is a 3% scale.
//! Turret seats route through tagged fragments this does not follow.

use std::collections::HashMap;

use sc_extract::{
    AnimationClips, AnimationDatabase, AssetSource, ChrParams, Fragment, Pose, RecordCollection,
    Skeleton,
};
use sc_items_visuals::Visuals;
use serde::{Deserialize, Serialize};
use tracing::{debug, warn};

use crate::{Placement, apply};

/// The character body a player is drawn with. The player picks it in the
/// character customizer; no record says which.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Body {
    Female,
    Male,
}

impl Body {
    /// The skeleton: the `Actor` record's geometry for [`Body::Male`]; the
    /// customizer's female body-type dummy's for [`Body::Female`].
    pub fn skeleton(self) -> &'static str {
        match self {
            Self::Female => "objects/characters/human/female_v2/export/bhf_skeleton_v2.chr",
            Self::Male => "objects/characters/human/male_v7/export/bhm_skeleton_v7.chr",
        }
    }
}

/// A body's skeleton and clips, read once to place eyes in seats.
#[derive(Debug, Clone)]
pub struct Pilot {
    body: Body,
    skeleton: Skeleton,
    head_cam: usize,
    clips: HashMap<String, String>,
}

/// A seated player's first-person camera, in the ship frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Eye {
    /// `HeadCam` averaged over the seat's idle, before the FOV pull.
    pub position: [f32; 3],
    /// The view with free look centred: the sit frame's +y.
    pub forward: [f32; 3],
    /// The idle clip the pose comes from.
    pub idle: String,
    /// Half the range `HeadCam` moves through over the idle, per axis of
    /// the skeleton's model space, metres.
    pub sway: [f32; 3],
}

impl Eye {
    /// The camera at vertical FOV `vertical_fov` (degrees, rendered):
    /// `CSCActorView::UpdateView` moves it along the view by
    /// `k/2 · (1/tan 32.5° − 1/tan(v/2))`, `k` = 0.05058 (constants read
    /// from the LIVE 4.10 executable): 4 mm back at 60°, 11.6 mm forward at
    /// 84°. The game floors `v` at 0.9 × a `FOVGlobalSettings` field, below
    /// every pilot seat's FOV, which this leaves out. The rendered `v`
    /// itself is [`FovLimits::rendered`](crate::FovLimits::rendered).
    pub fn at_fov(&self, vertical_fov: f32) -> [f32; 3] {
        const K: f32 = 0.05058;
        const REFERENCE_HALF_ANGLE: f32 = 32.5;
        let pull = K / 2.0
            * (1.0 / REFERENCE_HALF_ANGLE.to_radians().tan()
                - 1.0 / (vertical_fov / 2.0).to_radians().tan());
        std::array::from_fn(|i| self.position[i] + self.forward[i] * pull)
    }
}

impl Pilot {
    /// The player's Mannequin database: the `Actor` record's
    /// `SAnimatedCharacterComponentParams.animDatabase3P`.
    pub const PLAYER_ANIMATIONS: &'static str = "Animations/Mannequin/ADB/playerAnims.adb";

    /// Read `body`'s skeleton and the clips its `.chrparams` names. `None`
    /// (with a warning) when either is unreadable.
    pub fn read(assets: &AssetSource, body: Body) -> Option<Self> {
        let path = body.skeleton();
        let skeleton = match Skeleton::read(assets, path) {
            Ok(s) => s,
            Err(error) => {
                warn!(path, %error, "skeleton unreadable");
                return None;
            }
        };
        let Some(head_cam) = skeleton.bones.iter().position(|b| b.name == "HeadCam") else {
            warn!(path, "skeleton has no HeadCam");
            return None;
        };
        let clips = match ChrParams::read(assets, &ChrParams::path_for(path)) {
            Ok(p) => p.wildcard_clips(assets),
            Err(error) => {
                warn!(path, %error, "skeleton chrparams unreadable");
                return None;
            }
        };
        debug!(?body, clips = clips.len(), "pilot read");
        Some(Self {
            body,
            skeleton,
            head_cam,
            clips,
        })
    }

    /// The body read.
    pub fn body(&self) -> Body {
        self.body
    }

    /// The eye of a player seated in `seat` (a placement of
    /// [`HullGeometry`](crate::HullGeometry) with a [`Placement::sit`]).
    /// `None` for items that are not seats, or when a step of the chain is
    /// missing (with a debug line naming it).
    pub fn eye(&self, assets: &AssetSource, seat: &Placement, visuals: &Visuals) -> Option<Eye> {
        let params = visuals.get(&seat.item)?.seat.as_ref()?;
        let sit = seat.sit?;
        let mut fragments = Vec::new();
        seat_state(
            assets,
            Self::PLAYER_ANIMATIONS,
            &params.class_tag,
            0,
            &mut fragments,
        );
        let Some(idle) = fragments
            .iter()
            .find(|f| {
                f.tags.is_empty()
                    && matches!(&f.frag_tags[..], [t] if t.eq_ignore_ascii_case(&params.control_template))
            })
            .and_then(|f| f.layers.first()?.first())
        else {
            debug!(seat = %seat.path, template = %params.control_template, "no SeatState idle");
            return None;
        };
        let Some(path) = self.clips.get(&idle.name.to_ascii_lowercase()) else {
            debug!(seat = %seat.path, idle = %idle.name, "idle not among the skeleton's clips");
            return None;
        };
        let clip = match AnimationClips::read(assets, path) {
            Ok(c) => c.clips.into_iter().next()?,
            Err(error) => {
                warn!(path, %error, "idle clip unreadable");
                return None;
            }
        };
        let mut pose = Pose::new(&self.skeleton);
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        let mut sum = [0.0f32; 3];
        let frames = clip.last_frame() + 1;
        for f in 0..frames {
            pose.reset();
            pose.apply(&clip, f32::from(f), 1.0);
            let p = pose.model_space()[self.head_cam].position;
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
                sum[k] += p[k];
            }
        }
        let mean = sum.map(|v| v / f32::from(frames));
        let origin = apply(&sit, [0.0; 3]);
        let ahead = apply(&sit, [0.0, 1.0, 0.0]);
        let forward = normalise(std::array::from_fn(|i| ahead[i] - origin[i]));
        Some(Eye {
            position: apply(&sit, mean),
            forward,
            idle: idle.name.clone(),
            sway: std::array::from_fn(|k| (hi[k] - lo[k]) / 2.0),
        })
    }
}

/// Every `SeatState` option `adb` reaches through its sub-databases: its
/// own, then the untagged routes' after them, a route tagged with
/// `class_tag` before them (a seat's own database overrides the fallback).
fn seat_state(
    assets: &AssetSource,
    adb: &str,
    class_tag: &str,
    depth: usize,
    out: &mut Vec<Fragment>,
) {
    // Bounded: a routing cycle ends the walk.
    if depth > 8 {
        return;
    }
    let db = match AnimationDatabase::read(assets, adb) {
        Ok(db) => db,
        Err(error) => {
            warn!(adb, %error, "animation database unreadable");
            return;
        }
    };
    out.extend(
        db.fragments
            .into_iter()
            .filter(|f| f.id.eq_ignore_ascii_case("SeatState")),
    );
    for sub in db.sub_databases.iter().filter(|s| s.routes("SeatState")) {
        let tagged = match &sub.tags[..] {
            [] => false,
            [t] if !class_tag.is_empty() && t.eq_ignore_ascii_case(class_tag) => true,
            _ => continue,
        };
        let mut inner = Vec::new();
        seat_state(assets, &sub.file, class_tag, depth + 1, &mut inner);
        if tagged {
            inner.append(out);
            *out = inner;
        } else {
            out.append(&mut inner);
        }
    }
}

fn normalise(v: [f32; 3]) -> [f32; 3] {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if n > f32::EPSILON {
        v.map(|x| x / n)
    } else {
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fov_pull_matches_the_executable() {
        let eye = Eye {
            position: [0.0; 3],
            forward: [0.0, 1.0, 0.0],
            idle: String::new(),
            sway: [0.0; 3],
        };
        assert!((eye.at_fov(60.0)[1] + 0.0041).abs() < 1e-4);
        assert!((eye.at_fov(84.0)[1] - 0.0116).abs() < 1e-4);
        assert!(eye.at_fov(65.0)[1].abs() < 1e-6);
    }
}
