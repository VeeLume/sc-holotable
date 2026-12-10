//! The vertical FOV the game renders a seated player at.

use std::str::FromStr;

use sc_extract::generated::{ActorFOVViewParams, RecordLookup};
use sc_extract::{Datacore, Guid};
use sc_items_visuals::{FovMode, FovRequest};
use serde::{Deserialize, Serialize};
use tracing::warn;

/// The global vertical FOV limits (`ActorFOVViewParams.FOVGlobalSettings`)
/// and the rule that makes the rendered FOV from the player's setting and
/// the seat's request.
///
/// The rule, from `CSCActorView::GetDesiredFOV` in the LIVE 4.10
/// executable: the larger of the player's FOV
/// (`sc_discovery::Profile::fov`) and an `ApplyIfBigger` seat request,
/// clamped to [`FovLimits::vertical`] (also the slider's range). Checked
/// against screenshots: distant objects scale 1.553–1.563 for slider 85 →
/// 116 against 1.559 predicted.
///
/// ```no_run
/// # use sc_extract::{AssetConfig, AssetData, AssetSource, Datacore};
/// # let install = sc_discovery::discover_primary()?;
/// # let assets = AssetSource::from_install(&install)?;
/// # let data = AssetData::extract(&assets, &AssetConfig::minimal())?;
/// # let datacore = Datacore::parse(&assets, &data)?;
/// use sc_items_visuals::{FovMode, FovRequest};
/// use sc_vehicles::FovLimits;
///
/// let limits = FovLimits::build(&datacore).expect("FOVGlobalSettings");
/// let pilot_seat = FovRequest { fov: 60.0, mode: FovMode::ApplyIfBigger };
/// let player = install.profile()?.fov.unwrap_or(60.0);
/// println!("{:?}", limits.rendered(player, Some(&pilot_seat)));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FovLimits {
    /// `globalVerticalFOVLimit`: the lowest and highest vertical FOV,
    /// degrees (LIVE 4.10: 54, 84).
    pub vertical: [f32; 2],
    /// `globalFOVLerpSpeed`: how fast the view eases to a new FOV
    /// (raw; LIVE 4.10: 1.5).
    pub lerp_speed: f32,
}

impl FovLimits {
    /// `ActorFOVViewParams.FOVGlobalSettings`. No record references it (the
    /// client picks it, next to `SocialFOVViewParams` and
    /// `CombatFOVViewParams`), so it is pinned by its GUID; record GUIDs
    /// are stable across builds, and [`FovLimits::build`] warns when it is
    /// gone.
    pub const RECORD: &'static str = "b3fadb5f-d223-4bc7-93a7-363a2261c9d7";

    /// Read [`FovLimits::RECORD`]; `None` (with a warning) when the build
    /// lacks it.
    pub fn build(datacore: &Datacore) -> Option<Self> {
        let store = datacore.records();
        let guid = Guid::from_str(Self::RECORD).expect("a valid GUID literal");
        let Some(p) =
            ActorFOVViewParams::lookup(&store.records, &guid).and_then(|h| h.get(&store.pools))
        else {
            warn!(%guid, "FOVGlobalSettings missing: no FOV limits");
            return None;
        };
        let v = p
            .global_vertical_fovlimit
            .and_then(|h| h.get(&store.pools))?;
        Some(Self {
            vertical: [v.x, v.y],
            lerp_speed: p.global_fovlerp_speed,
        })
    }

    /// The vertical FOV rendered for a player who set `player` degrees,
    /// sitting in a seat that makes `request` (`None`: the seat asks for
    /// nothing). `None` for a `ForceAlways` or `ApplyIfLower` request,
    /// whose rule is not verified (no seat uses one in LIVE 4.10).
    pub fn rendered(&self, player: f32, request: Option<&FovRequest>) -> Option<f32> {
        let wanted = match request.map(|r| (&r.mode, r.fov)) {
            None | Some((FovMode::None, _)) => player,
            Some((FovMode::ApplyIfBigger, seat)) => player.max(seat),
            Some(_) => return None,
        };
        Some(wanted.clamp(self.vertical[0], self.vertical[1]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIVE: FovLimits = FovLimits {
        vertical: [54.0, 84.0],
        lerp_speed: 1.5,
    };

    fn bigger(fov: f32) -> FovRequest {
        FovRequest {
            fov,
            mode: FovMode::ApplyIfBigger,
        }
    }

    #[test]
    fn apply_if_bigger_takes_the_larger_then_clamps() {
        assert_eq!(LIVE.rendered(55.0, Some(&bigger(60.0))), Some(60.0));
        assert_eq!(LIVE.rendered(63.0883, Some(&bigger(60.0))), Some(63.0883));
        assert_eq!(LIVE.rendered(95.0, Some(&bigger(60.0))), Some(84.0));
        assert_eq!(LIVE.rendered(40.0, None), Some(54.0));
    }

    #[test]
    fn unverified_modes_give_none() {
        let force = FovRequest {
            fov: 70.0,
            mode: FovMode::ForceAlways,
        };
        assert_eq!(LIVE.rendered(60.0, Some(&force)), None);
    }
}
