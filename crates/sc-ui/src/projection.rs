//! Where a laid-out canvas lands on the player's screen.
//!
//! A [`Camera`] is the player's view: a pinhole at the eye with the rendered
//! vertical field of view. A [`Surface`] lays a canvas's pixels on a flat
//! rectangle in the camera's world; [`Surface::boxes`] turns a solved
//! [`Layout`] into screen-pixel boxes.
//!
//! - **Flight HUD** ([`Surface::stage`]): the player lens's AR stage
//!   (`H_HUD_Vehicle_Ports`, `base_AR Container/base_Transform`) lies
//!   `cardStageRadius` (1 m) in front of the camera and moves with it. With
//!   every scale applied its layout is in metres, so one unit at the stage
//!   subtends `tan θ = units / radius` (`hud_ar_stage_probe`). Measured
//!   (LIVE 4.10, four ships, 2560 × 1440): sizes and spacing inside a block
//!   to ±1 px (R-ALT to VSI 21.4 px at FOV 60, 13.8 px at 84; measured
//!   21–22 and 13.5–15). Not modelled: where each `ADV_HUD_*` block sits
//!   in the stage's flex row is decided at runtime (the static row puts
//!   the speed and afterburner bars at `tan` −0.153 / +0.330, the screen
//!   shows them at ±0.261), and the rows sit `tan` 0.004–0.035 lower per
//!   seat than the stage puts them.
//! - **Ship HUD cards** ([`Surface::card`]): a card in a ship's HUD root
//!   scene is fixed to the ship (the projector's frame), so the eye's place
//!   matters. How a card maps its canvas's pixels to metres is **not** in
//!   the data yet: the mining card (`card_Mining`, 0.9 × 0.9 m, hosting a
//!   1920 × 1080 dashboard) measures about 6.0 × 10⁻⁴ m per dashboard pixel
//!   in the Golem and the Hyun, 1.28 times 0.9 m / 1920. The caller passes
//!   the scale.
//!
//! Screen pixels have their origin at the top-left corner, y down, like
//! canvas pixels.
//!
//! ```no_run
//! use sc_ui::{Camera, Canvases, RecordCollection, Surface};
//!
//! # fn demo(canvases: &Canvases, ports: &sc_extract::Guid) -> Option<()> {
//! let camera = Camera::forward_view(60.0, [2560.0, 1440.0]);
//! let canvas = canvases.get(ports)?;
//! let layout = canvas.layout(canvas.size);
//! let stage = canvas.by_path("base_AR Container/base_Transform")?;
//! let stage_rect = layout[stage.id.index()].placement.rect()?;
//! let surface = Surface::stage(&camera, stage_rect, 1.0);
//! for h in canvases.hosted(ports) {
//!     let boxes = surface.boxes(&h.layout(canvases)?, &camera);
//!     println!("{:?}", boxes.first());
//! }
//! # Some(())
//! # }
//! ```

use serde::{Deserialize, Serialize};

use crate::{Layout, Rect};

/// The player's view: a pinhole camera.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    /// The eye, in the world the surfaces are placed in (metres).
    pub position: [f32; 3],
    /// Unit vector to the screen's right.
    pub right: [f32; 3],
    /// Unit vector to the screen's top.
    pub up: [f32; 3],
    /// Unit vector along the view.
    pub forward: [f32; 3],
    /// The rendered vertical field of view, degrees (pilot seats:
    /// `min(84, max(player setting, 60))`).
    pub vertical_fov: f32,
    /// The screen size in pixels.
    pub viewport: [f32; 2],
}

impl Camera {
    /// A camera at the origin looking along +y with +z up (x right): the
    /// frame for camera-locked surfaces such as [`Surface::stage`].
    pub fn forward_view(vertical_fov: f32, viewport: [f32; 2]) -> Self {
        Self {
            position: [0.0; 3],
            right: [1.0, 0.0, 0.0],
            up: [0.0, 0.0, 1.0],
            forward: [0.0, 1.0, 0.0],
            vertical_fov,
            viewport,
        }
    }

    /// Screen pixels per unit of `tan θ` off the view axis:
    /// `(H / 2) / tan(v / 2)`.
    pub fn focal(&self) -> f32 {
        self.viewport[1] / 2.0 / (self.vertical_fov.to_radians() / 2.0).tan()
    }

    /// Where a world point lands on the screen; `None` behind the eye.
    pub fn project(&self, point: [f32; 3]) -> Option<[f32; 2]> {
        let d = sub(point, self.position);
        let depth = dot(d, self.forward);
        if depth <= f32::EPSILON {
            return None;
        }
        let f = self.focal() / depth;
        Some([
            self.viewport[0] / 2.0 + f * dot(d, self.right),
            self.viewport[1] / 2.0 - f * dot(d, self.up),
        ])
    }
}

/// A canvas's pixels laid on a flat rectangle in the camera's world: canvas
/// point `(x, y)` sits at `origin + x · x_axis + y · y_axis`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Surface {
    /// The world point of canvas pixel `(0, 0)`.
    pub origin: [f32; 3],
    /// The world step of one canvas pixel to the right (metres).
    pub x_axis: [f32; 3],
    /// The world step of one canvas pixel down (metres).
    pub y_axis: [f32; 3],
}

impl Surface {
    /// The player lens's AR stage, `radius` metres in front of `camera`
    /// (the projectors' `cardStageRadius`, 1 m), centred on the view axis.
    /// `stage` is the stage widget's solved rect
    /// (`base_AR Container/base_Transform` in `H_HUD_Vehicle_Ports`); a
    /// layout unit is a metre.
    pub fn stage(camera: &Camera, stage: Rect, radius: f32) -> Self {
        let centre = [stage.x + stage.w / 2.0, stage.y + stage.h / 2.0];
        let plane = add(camera.position, scale(camera.forward, radius));
        let x_axis = camera.right;
        let y_axis = scale(camera.up, -1.0);
        Self {
            origin: sub(
                plane,
                add(scale(x_axis, centre[0]), scale(y_axis, centre[1])),
            ),
            x_axis,
            y_axis,
        }
    }

    /// A canvas drawn on a card of a ship's HUD root scene, centred on the
    /// card (unverified), at `metres_per_px` (not in the data; see the
    /// module docs).
    ///
    /// `scene` places the HUD root scene in the world: a row-major 3×4
    /// transform whose x axis is the scene's right and y axis its down (a
    /// projector's `hud_plane` frame: x right, y down, z forward). `card` is
    /// the card widget's solved rect in scene metres, `canvas` the hosted
    /// canvas's size in its pixels.
    pub fn card(scene: &[[f32; 4]; 3], card: Rect, canvas: [f32; 2], metres_per_px: f32) -> Self {
        let point = |x: f32, y: f32| {
            std::array::from_fn(|i| scene[i][0] * x + scene[i][1] * y + scene[i][3])
        };
        let column = |j: usize| -> [f32; 3] { std::array::from_fn(|i| scene[i][j]) };
        let x_axis = scale(normalise(column(0)), metres_per_px);
        let y_axis = scale(normalise(column(1)), metres_per_px);
        let centre: [f32; 3] = point(card.x + card.w / 2.0, card.y + card.h / 2.0);
        Self {
            origin: sub(
                centre,
                add(
                    scale(x_axis, canvas[0] / 2.0),
                    scale(y_axis, canvas[1] / 2.0),
                ),
            ),
            x_axis,
            y_axis,
        }
    }

    /// The world point of canvas point `p`.
    pub fn point(&self, p: [f32; 2]) -> [f32; 3] {
        add(
            self.origin,
            add(scale(self.x_axis, p[0]), scale(self.y_axis, p[1])),
        )
    }

    /// The screen box around a canvas rect: its four corners projected.
    /// `None` when a corner is behind the eye.
    pub fn project(&self, rect: Rect, camera: &Camera) -> Option<Rect> {
        let corners = [
            [rect.x, rect.y],
            [rect.x + rect.w, rect.y],
            [rect.x, rect.y + rect.h],
            [rect.x + rect.w, rect.y + rect.h],
        ];
        let mut lo = [f32::MAX; 2];
        let mut hi = [f32::MIN; 2];
        for c in corners {
            let s = camera.project(self.point(c))?;
            for k in 0..2 {
                lo[k] = lo[k].min(s[k]);
                hi[k] = hi[k].max(s[k]);
            }
        }
        Some(Rect::new(lo[0], lo[1], hi[0] - lo[0], hi[1] - lo[1]))
    }

    /// Screen boxes for a canvas's layout, indexed like it: the first
    /// instance of each widget whose rect the data decides
    /// ([`crate::Placement::Solved`]), `None` for the rest.
    pub fn boxes(&self, layout: &[Layout], camera: &Camera) -> Vec<Option<Rect>> {
        layout
            .iter()
            .map(|l| l.placement.rect().and_then(|r| self.project(r, camera)))
            .collect()
    }
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + b[i])
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| a[i] - b[i])
}

fn scale(a: [f32; 3], k: f32) -> [f32; 3] {
    a.map(|v| v * k)
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn normalise(a: [f32; 3]) -> [f32; 3] {
    let n = dot(a, a).sqrt();
    if n > f32::EPSILON {
        scale(a, 1.0 / n)
    } else {
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn stage_rows_land_at_tan_times_focal() {
        // 2560×1440 at vertical FOV 60: focal = 720 / tan 30°.
        let camera = Camera::forward_view(60.0, [2560.0, 1440.0]);
        let focal = 720.0 / 30f32.to_radians().tan();
        assert!(close(camera.focal(), focal));
        let surface = Surface::stage(&camera, Rect::new(-0.65, -0.5, 1.3, 1.0), 1.0);
        // A row 0.06 m below the stage centre, 0.261 m right of it.
        let b = surface
            .project(Rect::new(0.261, 0.06, 0.0, 0.0), &camera)
            .expect("in front");
        assert!(close(b.x, 1280.0 + 0.261 * focal));
        assert!(close(b.y, 720.0 + 0.06 * focal));
    }

    #[test]
    fn card_maps_its_centre_and_scale() {
        // A scene 0.7 m ahead of the eye, x right, y down (z up negated).
        let scene = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.7],
            [0.0, -1.0, 0.0, 0.0],
        ];
        let camera = Camera::forward_view(60.0, [2560.0, 1440.0]);
        let surface = Surface::card(
            &scene,
            Rect::new(-0.45, -0.45, 0.9, 0.9),
            [1920.0, 1080.0],
            6e-4,
        );
        let centre = surface
            .project(Rect::new(960.0, 540.0, 0.0, 0.0), &camera)
            .expect("in front");
        assert!(close(centre.x, 1280.0) && close(centre.y, 720.0));
        // 100 dashboard px = 0.06 m at 0.7 m.
        let b = surface
            .project(Rect::new(960.0, 540.0, 100.0, 0.0), &camera)
            .expect("in front");
        assert!(close(b.w, 0.06 / 0.7 * camera.focal()));
    }

    #[test]
    fn behind_the_eye_has_no_box() {
        let camera = Camera::forward_view(60.0, [1920.0, 1080.0]);
        assert_eq!(camera.project([0.0, -1.0, 0.0]), None);
    }
}
