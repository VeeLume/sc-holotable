//! The air of a planet or moon, and the dust that lies on its ground.

use std::f64::consts::{LN_2, PI};

use sc_extract::{AssetSource, Error, Result, Texture};
use sc_locations::Body;
use serde::Deserialize;

use crate::climate::ClimateMap;
use crate::planet::Planet;
use crate::trig::map_coordinates;
use crate::vector::{Vector, length, unit};

/// The client works on every body as if it had this radius, km, and takes the
/// strengths in the files for that size.
const MODEL_RADIUS: f64 = 6360.0;
/// Scattering over extinction of the haze.
const HAZE_ALBEDO: f64 = 0.9;

/// The air of one planet or moon: what it takes from light and what it adds.
///
/// Most of what a landscape looks like from a distance is this. On Hurston
/// half the light is gone after about 3 km near the ground, the blue first.
///
/// Every length is in metres and every strength per metre, as they apply to
/// the body in its own size. The files hold the strengths for a planet of
/// 6360 km radius, so the air of a small moon is many times as dense as they
/// seem to say.
///
/// # How the game draws it
///
/// Along a ray from the camera, light from behind is dimmed by the
/// [`extinction`](Self::extinction) it passes, `exp(-sum)`. Each stretch adds,
/// dimmed the same way, for every ingredient of the air
///
/// `scattering * (sun * phase(angle) + sky)`
///
/// where `sun` is the sunlight that gets through the air to that point, in
/// the colour of the [`Sun`](crate::Sun),
/// `phase` is [`Haze::phase`] for the angle between the ray and the direction
/// to the sun, and `sky` is light scattered more than once, which the game
/// works out in advance and which is not given here. The sum is multiplied by
/// [`tint`](Self::tint).
///
/// ```no_run
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// # let assets = sc_extract::AssetSource::from_install(&sc_discovery::discover_primary()?)?;
/// # let body: sc_locations::Body = todo!();
/// use sc_surface::Air;
///
/// if let Some(air) = Air::read(&assets, &body)? {
///     let eye = [0.0, 0.0, air.radius + 50.0];
///     let hill = [5000.0, 0.0, air.radius + 50.0];
///     println!("{:?} of its light arrives", air.transmittance(eye, hill));
/// }
/// # Ok(())
/// # }
/// ```
pub struct Air {
    /// The radius heights count from, m, as
    /// [`Surface::radius`](crate::Surface::radius).
    pub radius: f64,
    /// Where the air ends over the radius, m.
    pub height: f64,
    /// Scattering by the gas itself, which makes a sky blue.
    pub gas: Haze,
    /// Scattering by fine dust and droplets.
    pub haze: Haze,
    /// The haze, and that of the fog, scatters sunlight only along rays longer
    /// than the first length, and in full once they are longer by the second,
    /// m. `None` where it always does.
    pub haze_ramp: Option<[f64; 2]>,
    /// A layer that only swallows light.
    pub absorption: Option<Absorption>,
    /// Dust or fog on the ground.
    pub fog: Option<GroundFog>,
    /// Colour that all light scattered by the air is multiplied by, linear.
    pub tint: [f64; 3],
    /// The game's factor on light from the sky, by day and by night.
    pub sky_boost: [f64; 2],
    /// The glow of the sky at night, linear.
    pub night_sky: [f64; 3],
}

/// One ingredient of the air that scatters light. Red, green and blue.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Haze {
    /// Share of light scattered per metre at the radius.
    pub scattering: [f64; 3],
    /// Share taken from a ray per metre at the radius; what is not scattered
    /// is swallowed.
    pub extinction: [f64; 3],
    /// It thins to 1/e over this height, m.
    pub scale_height: f64,
    /// How much it scatters forward: 0 for as much backward, towards 1 for a
    /// bright glow around the sun.
    pub forwardness: f64,
}

/// A layer that swallows light, densest at one height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Absorption {
    /// Share taken per metre where it is densest.
    pub extinction: [f64; 3],
    /// Of its middle over the radius, m.
    pub height: f64,
    /// Hardly anything is left half of this above and below, m.
    pub thickness: f64,
}

/// Dust or fog that lies on the ground, by a map of the body.
pub struct GroundFog {
    pub gas: FogLayer,
    pub haze: FogLayer,
    /// The map as the game ships it: red is the fog's level within
    /// [`levels`](Self::levels), green how dense it is. Its left edge is at
    /// 0 E.
    pub texture: Texture,
    /// The levels of the map's 0 and 1 over the radius, m.
    pub levels: [f64; 2],
    /// The camera sees no fog from the first height over the radius, and all
    /// of it from the second, m. `None` where it always does.
    ///
    /// Pyro VI and two moons of Pyro V have the second above the first: there
    /// the client shows the fog from high up only.
    pub fade: Option<[f64; 2]>,
    /// The sun clears it.
    pub clearing: Option<FogClearing>,
    map: ClimateMap,
}

/// One ingredient of the ground fog.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FogLayer {
    /// As it scatters where it is densest. Its scale height is that of the
    /// exponential inside the layer, which [`density`](Self::density) bends to
    /// end at zero.
    pub haze: Haze,
    /// How far below the fog's level it ends, m.
    pub start: f64,
    /// From there down it gets denser over this length, m, and stays so below.
    pub length: f64,
}

/// How the sun clears ground fog: only on Nyx I in LIVE 5.0.
///
/// With `s` the cosine of the sun's angle to the zenith, `strength *
/// 2^-(2^-(steepness * s + offset))` is taken from the fog's density.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FogClearing {
    pub strength: f64,
    pub steepness: f64,
    pub offset: f64,
    /// It lags behind the sun by this share of a turn around the axis.
    pub turn: f64,
}

impl Haze {
    /// How much of the scattered light goes in a direction, per steradian, by
    /// the cosine of the angle between it and the light's: 1 straight on.
    pub fn phase(&self, cosine: f64) -> f64 {
        let (g, square) = (self.forwardness, self.forwardness * self.forwardness);
        let spread = 3.0 / (8.0 * PI) * (1.0 - square) / (2.0 + square);
        spread * (1.0 + cosine * cosine) / (1.0 + square - 2.0 * g * cosine).powf(1.5)
    }

    fn at(&self, height: f64) -> [f64; 3] {
        let density = (-height / self.scale_height).exp();
        self.extinction.map(|e| e * density)
    }
}

impl Absorption {
    /// How dense it is at a height over the radius, of its densest.
    pub fn density(&self, height: f64) -> f64 {
        let off = (height - self.height).abs() / (self.thickness / 2.0);
        (-6.0 * off.powf(2.5)).exp()
    }
}

impl FogLayer {
    /// How dense it is, of its densest, at a height over the fog's level, m:
    /// negative below it.
    pub fn density(&self, height: f64) -> f64 {
        let below = -(height + self.start);
        let grown = |depth: f64| (depth / self.haze.scale_height).exp_m1();
        if below >= self.length {
            1.0
        } else if below <= 0.0 {
            0.0
        } else {
            grown(below) / grown(self.length)
        }
    }
}

impl GroundFog {
    /// The fog's level over the radius, m, and how dense it is, 0..1,
    /// straight above or below a position in the body's frame.
    pub fn level(&self, position: [f64; 3]) -> [f64; 2] {
        let [level, amount] = self.map.sample(map_coordinates(unit(position)));
        let [low, high] = self.levels;
        [low + (high - low) * level / 255.0, amount / 255.0]
    }

    /// How much of the fog a camera sees at a height over the radius, m.
    pub fn visible(&self, camera: f64) -> f64 {
        self.fade.map_or(1.0, |[none, all]| {
            ((none - camera) / (none - all)).clamp(0.0, 1.0)
        })
    }

    fn extinction(&self, position: Vector, height: f64) -> [f64; 3] {
        let [level, amount] = self.level(position);
        let [gas, haze] = [&self.gas, &self.haze].map(|l| l.density(height - level) * amount);
        [0, 1, 2].map(|c| self.gas.haze.extinction[c] * gas + self.haze.haze.extinction[c] * haze)
    }
}

impl Air {
    /// The air of `body`; `None` when its container holds no planet document.
    ///
    /// Unlike [`Surface::read`](crate::Surface::read) this knows gas giants
    /// and ArcCorp as well.
    pub fn read(assets: &AssetSource, body: &Body) -> Result<Option<Self>> {
        let Some(planet) = Planet::read(assets, body)? else {
            return Ok(None);
        };
        let Some(air) = planet.air else {
            return Ok(None);
        };
        let radius = planet.general.sphere.radius;
        let fog = match planet.fog {
            Some(fog) if fog.general.enabled => Some(fog.read(assets, radius)?),
            _ => None,
        };
        Ok(Some(air.scaled(radius, fog)))
    }

    /// The share of light taken per metre at a position in the body's frame,
    /// with all of the ground fog, as if the sun had cleared none.
    pub fn extinction(&self, position: [f64; 3]) -> [f64; 3] {
        let height = length(position) - self.radius;
        if height > self.height {
            return [0.0; 3];
        }
        let (gas, haze) = (self.gas.at(height), self.haze.at(height));
        let layer = self
            .absorption
            .map_or([0.0; 3], |a| a.extinction.map(|e| e * a.density(height)));
        let fog = (self.fog.as_ref()).map_or([0.0; 3], |f| f.extinction(position, height));
        [0, 1, 2].map(|c| gas[c] + haze[c] + layer[c] + fog[c])
    }

    /// The share of light that arrives from one position at another, in the
    /// body's frame, m. The ground is not in its way.
    pub fn transmittance(&self, from: [f64; 3], to: [f64; 3]) -> [f64; 3] {
        /// Of the sum, by Simpson's rule.
        const STEPS: usize = 128;
        let way = [0, 1, 2].map(|c| to[c] - from[c]);
        let mut sum = [0.0; 3];
        for i in 0..=STEPS {
            let at = i as f64 / STEPS as f64;
            let weight = match i {
                0 | STEPS => 1.0,
                i if i % 2 == 1 => 4.0,
                _ => 2.0,
            };
            let part = self.extinction([0, 1, 2].map(|c| from[c] + way[c] * at));
            for (sum, part) in sum.iter_mut().zip(part) {
                *sum += part * weight;
            }
        }
        sum.map(|s| (-s * length(way) / (3 * STEPS) as f64).exp())
    }
}

/// `atmoParams` of the planet document: heights in km of the body's own size,
/// strengths per km of one of [`MODEL_RADIUS`].
#[derive(Deserialize)]
pub(crate) struct RawAir {
    #[serde(rename = "General")]
    general: RawGeneral,
    #[serde(rename = "Rayleigh")]
    gas: RawHaze,
    #[serde(rename = "Mie")]
    haze: RawHaze,
    #[serde(rename = "Absorption")]
    absorption: RawAbsorption,
    #[serde(rename = "Shading")]
    shading: RawShading,
    #[serde(rename = "NightSky")]
    night: RawNight,
}

#[derive(Deserialize)]
struct RawGeneral {
    #[serde(rename = "AtmoHeight")]
    height: f64,
}

#[derive(Deserialize)]
struct RawHaze {
    #[serde(rename = "HeightScale")]
    height: f64,
    #[serde(rename = "Beta")]
    scattering: [f64; 3],
    #[serde(rename = "G", default)]
    forwardness: f64,
    /// Both in km of the model.
    #[serde(rename = "RampStart", default)]
    ramp_start: f64,
    #[serde(rename = "RampDistance", default)]
    ramp_length: f64,
}

#[derive(Deserialize)]
struct RawAbsorption {
    #[serde(rename = "LayerHeight")]
    height: f64,
    #[serde(rename = "LayerThickness")]
    thickness: f64,
    #[serde(rename = "Beta")]
    extinction: [f64; 3],
}

#[derive(Deserialize)]
struct RawShading {
    #[serde(rename = "SkyIrradianceBoost")]
    day_boost: f64,
    #[serde(rename = "NightSkyIrradianceBoost")]
    night_boost: f64,
    #[serde(rename = "InscatterTint")]
    tint: [f64; 3],
}

#[derive(Deserialize)]
struct RawNight {
    #[serde(rename = "Brightness")]
    brightness: f64,
    #[serde(rename = "Tint")]
    tint: [f64; 3],
}

/// Per metre of a body, from per km of the model.
fn per_metre(strength: [f64; 3], radius: f64) -> [f64; 3] {
    strength.map(|s| s * MODEL_RADIUS / radius)
}

impl RawAir {
    /// Where the air ends over the radius, m.
    pub(crate) fn top(&self) -> f64 {
        self.general.height * 1000.0
    }

    fn scaled(self, radius: f64, fog: Option<GroundFog>) -> Air {
        let haze = |raw: &RawHaze, albedo: f64| {
            let scattering = per_metre(raw.scattering, radius);
            Haze {
                scattering,
                extinction: scattering.map(|s| s / albedo),
                scale_height: raw.height * 1000.0,
                forwardness: raw.forwardness,
            }
        };
        let ramp = [self.haze.ramp_start, self.haze.ramp_length];
        let absorption = &self.absorption;
        Air {
            radius,
            height: self.top(),
            gas: haze(&self.gas, 1.0),
            haze: haze(&self.haze, HAZE_ALBEDO),
            // The client leaves shorter ones out.
            haze_ramp: (ramp[1] >= 0.001).then(|| ramp.map(|km| km * radius / MODEL_RADIUS)),
            absorption: (absorption.thickness > 0.0).then(|| Absorption {
                extinction: per_metre(absorption.extinction, radius),
                height: absorption.height * 1000.0,
                thickness: absorption.thickness * 1000.0,
            }),
            fog,
            tint: self.shading.tint,
            sky_boost: [self.shading.day_boost, self.shading.night_boost],
            night_sky: self.night.tint.map(|c| c * self.night.brightness),
        }
    }
}

/// `groundFogParams` of the planet document, in the same units.
#[derive(Deserialize)]
pub(crate) struct RawFog {
    #[serde(rename = "General")]
    general: RawFogGeneral,
    #[serde(rename = "Rayleigh")]
    gas: RawFogLayer,
    #[serde(rename = "Mie")]
    haze: RawFogLayer,
    #[serde(rename = "Dissipation")]
    clearing: RawClearing,
    #[serde(rename = "Textures")]
    textures: RawFogTextures,
}

#[derive(Deserialize)]
struct RawFogGeneral {
    #[serde(rename = "Enabled")]
    enabled: bool,
    #[serde(rename = "MinFogHeight")]
    low: f64,
    #[serde(rename = "MaxFogHeight")]
    high: f64,
    #[serde(rename = "EnableHeightBasedFadeIn")]
    fades: bool,
    #[serde(rename = "FadeInHeightTop")]
    fade_top: f64,
    #[serde(rename = "FadeInHeightBottom")]
    fade_bottom: f64,
}

#[derive(Deserialize)]
struct RawFogLayer {
    /// Powers of two per km.
    #[serde(rename = "GradientScale")]
    gradient: f64,
    #[serde(rename = "GradientStart")]
    start: f64,
    #[serde(rename = "GradientLength")]
    length: f64,
    #[serde(rename = "Intensity")]
    intensity: f64,
    /// Scattering.
    #[serde(rename = "Beta")]
    scattering: Option<[f64; 3]>,
    /// What the haze has instead in documents saved lately.
    #[serde(rename = "BetaEx")]
    extinction: Option<[f64; 3]>,
    #[serde(rename = "Albedo")]
    albedo: Option<f64>,
    #[serde(rename = "G", default)]
    forwardness: f64,
}

#[derive(Deserialize)]
struct RawClearing {
    #[serde(rename = "PhaseShift")]
    turn: f64,
    #[serde(rename = "Slope")]
    slope: f64,
    #[serde(rename = "Bias")]
    bias: f64,
    #[serde(rename = "Scale")]
    strength: f64,
}

#[derive(Deserialize)]
struct RawFogTextures {
    #[serde(rename = "globalHeightMap")]
    map: String,
}

impl RawFogLayer {
    /// `albedo` is what the client takes when the document names none.
    fn scaled(&self, radius: f64, albedo: f64) -> FogLayer {
        let albedo = self.albedo.unwrap_or(albedo).clamp(0.01, 1.0);
        let extinction = self
            .extinction
            .or(self.scattering.map(|s| s.map(|s| s / albedo)))
            .unwrap_or_default();
        let extinction = per_metre(extinction, radius).map(|e| e * self.intensity);
        // The client never has it even.
        let gradient = self.gradient.max(0.01 / self.length.max(0.001));
        FogLayer {
            haze: Haze {
                scattering: extinction.map(|e| e * albedo),
                extinction,
                scale_height: 1000.0 / (gradient * LN_2),
                forwardness: self.forwardness,
            },
            start: self.start * 1000.0,
            length: self.length * 1000.0,
        }
    }
}

impl RawFog {
    fn read(self, assets: &AssetSource, radius: f64) -> Result<GroundFog> {
        let path = &self.textures.map;
        let texture = Texture::read(assets, path)?;
        let map = ClimateMap::from_dds(&texture)
            .ok_or_else(|| Error::Texture(format!("{path}: not a BC5 fog map")))?;
        let (general, clearing) = (&self.general, &self.clearing);
        let metres = |km: [f64; 2]| km.map(|km| km * 1000.0);
        Ok(GroundFog {
            gas: self.gas.scaled(radius, 1.0),
            haze: self.haze.scaled(radius, HAZE_ALBEDO),
            texture,
            levels: metres([general.low, general.high]),
            fade: (general.fades).then(|| metres([general.fade_top, general.fade_bottom])),
            clearing: (clearing.strength > 0.0).then_some(FogClearing {
                strength: clearing.strength,
                steepness: clearing.slope,
                offset: clearing.bias * 10.0,
                turn: clearing.turn,
            }),
            map,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HAZE: Haze = Haze {
        scattering: [1.0; 3],
        extinction: [1.0; 3],
        scale_height: 200.0,
        forwardness: 0.5,
    };

    #[test]
    fn a_phase_spreads_all_light() {
        for forwardness in [0.0, 0.5, 0.9] {
            let haze = Haze {
                forwardness,
                ..HAZE
            };
            let steps = 200_000;
            let sum: f64 = (0..steps)
                .map(|i| haze.phase((f64::from(i) + 0.5) / f64::from(steps) * 2.0 - 1.0))
                .sum();
            let all = sum * 4.0 * PI / f64::from(steps);
            assert!((all - 1.0).abs() < 1e-6, "{forwardness}: {all}");
        }
    }

    #[test]
    fn fog_ends_at_its_level_and_is_whole_below() {
        let layer = FogLayer {
            haze: HAZE,
            start: 100.0,
            length: 500.0,
        };
        assert_eq!(layer.density(0.0), 0.0);
        assert_eq!(layer.density(-100.0), 0.0);
        assert_eq!(layer.density(-600.0), 1.0);
        assert_eq!(layer.density(-9000.0), 1.0);
        // As the client's shader has it: powers of two, rescaled.
        let power = |h: f64| 2f64.powf(-(h + 100.0) / 200.0 / LN_2);
        let rescaled = (power(-300.0) - 1.0) / (power(-600.0) - 1.0);
        assert!((layer.density(-300.0) - rescaled).abs() < 1e-12);
    }

    #[test]
    fn air_is_scaled_to_the_body() {
        let raw: RawAir = serde_json::from_str(
            r#"{"General":{"AtmoHeight":80},
            "Rayleigh":{"HeightScale":10,"Beta":[0.002,0.003,0.004]},
            "Mie":{"HeightScale":2,"Beta":[0.0045,0.0045,0.0045],"G":0.5,
                "RampStart":0,"RampDistance":6.36},
            "Absorption":{"LayerHeight":1,"LayerThickness":0,"Beta":[1,1,1]},
            "Shading":{"SkyIrradianceBoost":0.5,"NightSkyIrradianceBoost":2,
                "InscatterTint":[1,0.9,0.7]},
            "NightSky":{"Brightness":0.5,"Tint":[1,1,1]}}"#,
        )
        .expect("a document");
        let air = raw.scaled(636_000.0, None);
        let ramp = air.haze_ramp.expect("a ramp");
        assert!(ramp[0] == 0.0 && (ramp[1] - 636.0).abs() < 1e-9, "{ramp:?}");
        assert!(air.absorption.is_none(), "a layer without thickness");
        // 0.002 + 0.0045 / 0.9 per km, ten times as dense: 0.07 per km.
        let [red, ..] = air.extinction([0.0, 0.0, 636_000.0]);
        assert!((red - 7e-5).abs() < 1e-12, "{red}");
        let [red, ..] = air.transmittance([0.0, 0.0, 636_000.0], [10.0, 0.0, 636_000.0]);
        assert!((red - (-7e-4f64).exp()).abs() < 1e-6, "{red}");
    }
}
