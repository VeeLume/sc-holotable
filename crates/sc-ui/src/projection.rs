//! Where a laid-out canvas lands on the player's screen.
//!
//! A [`Camera`] is the player's view: a pinhole at the eye with the rendered
//! vertical field of view. A [`Surface`] lays a canvas's pixels on a flat
//! rectangle in the camera's world; [`Surface::boxes`] turns a solved
//! [`Layout`] into screen-pixel boxes.
//!
//! - **Flight HUD** ([`Surface::stage`]): the player lens's AR stage
//!   (`H_HUD_Vehicle_Ports`, `base_AR Container/base_Transform`) lies
//!   `cardStageRadius` (1 m) from the eye. It follows the eye's position
//!   but faces along the ship: with free look it stays on the ship's axis
//!   while the view turns. Head turned 44° in the Golem (FOV 63, eye 3 cm
//!   off): CPLD, SCM GUN, speed and H-FUEL land 8–14 px from that model, 60
//!   px from a stage fixed in the ship and ~950 px from one locked to the
//!   view (`r_DisplayInfo`'s camera angles round to 1°, 20 px). The visor's
//!   own text (GIMBAL, GROUP, chat) is another layer, fixed on screen. With
//!   every scale applied the stage's layout is in metres, so one unit
//!   subtends `tan θ = units / radius` (`hud_ar_stage_probe`). Measured
//!   (LIVE 4.10, four ships, 2560 × 1440): sizes and spacing inside a block
//!   to ±1 px (R-ALT to VSI 21.4 px at FOV 60, 13.8 px at 84; measured
//!   21–22 and 13.5–15). Not modelled: where each `ADV_HUD_*` block sits
//!   in the stage's flex row is decided at runtime (the static row puts
//!   the speed and afterburner bars at `tan` −0.153 / +0.330, the screen
//!   shows them at ±0.261), and the rows sit `tan` 0.004–0.035 lower per
//!   seat than the stage puts them.
//! - **Ship HUD cards** ([`Surface::card`]): a card in a ship's HUD root
//!   scene is fixed to the ship (the projector's `hud_plane` frame: x right,
//!   y down, z away from the pilot, metres), so the eye's place matters.
//!   The canvas a card hosts is centred on the card, its design width
//!   spanning the card's `scale` in metres, at the card's `position.z`: the
//!   card's own size bounds it but does not scale it. Measured (LIVE 4.10,
//!   `card_Mining`, 0.9 × 0.9 at z −0.1, scale 1, 1920 px dashboards):
//!   the LASER RANGE / CHARGE LEVEL titles land 566.8 / 534.0 px apart in
//!   the Golem at FOV 60 / 63 (screenshots 571.0 / 537.5) and 429.6 px in
//!   the Hyun at 63 (425.0), within 2–7 px of where they are across, eye
//!   from `r_DisplayInfo` (which rounds to 1 cm, 17–20 px here); the card's
//!   0.9 m would put them 510 px apart. Every card in the data hosts a
//!   1920-px canvas in a 1920-px root, so which of the two widths sets the
//!   scale, and the card `scale` factor, are not tested.
//!
//! In a ship the view looks along the pilot seat's sit frame with free
//! look centred ([`Camera::along`]). The eye comes from data
//! (`sc_vehicles::Pilot::eye`, 2–3 cm ahead of the game's, which widens a
//! 0.7 m card by 3–4%) or from the game's `r_DisplayInfo`.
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

use sc_extract::RecordCollection;

use crate::{Canvases, Hosted, Layout, Rect, Widget, WidgetKind};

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
    /// view with free look centred, in a frame whose +y is the ship's
    /// forward. Build [`Surface::stage`] from it; with the head turned,
    /// project the stage's boxes with the turned camera at the same eye.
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

    /// A camera at `position` looking along `frame`'s +y with its +z up and
    /// +x right (a row-major 3×4 transform; its translation is ignored):
    /// in a ship, the pilot seat's `sc_vehicles::Placement::sit`, with
    /// free look centred.
    pub fn along(
        frame: &[[f32; 4]; 3],
        position: [f32; 3],
        vertical_fov: f32,
        viewport: [f32; 2],
    ) -> Self {
        let column = |j: usize| -> [f32; 3] { normalise(std::array::from_fn(|i| frame[i][j])) };
        Self {
            position,
            right: column(0),
            up: column(2),
            forward: column(1),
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
    /// The player lens's AR stage, `radius` metres along `camera`'s view
    /// (the projectors' `cardStageRadius`, 1 m), centred on that axis.
    /// Pass the view with free look centred ([`Camera::along`] the pilot
    /// seat's sit frame, or [`Camera::forward_view`]): the stage follows
    /// the eye's position but not the head's turn, so for a turned head
    /// keep this surface and project it with the turned camera at the same
    /// eye. `stage` is the stage widget's solved rect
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

    /// The surface of a canvas drawn into a card of the root scene `hosted`
    /// comes from ([`Canvases::hosted`] of a HUD root canvas): the card is
    /// the nearest card around the canvas widget hosting it. `None` unless
    /// that canvas widget sits in the root itself, inside a card whose rect
    /// is solved. The canvases nested in it share its surface: they are on
    /// its screen ([`crate::Hosted::screen`]).
    ///
    /// `scene` places the root scene in the world, as for [`Surface::card`]:
    /// in a ship, the HUD projector's placement
    /// (`sc_vehicles::HullGeometry::placements`, the projector named by
    /// `sc_vehicles::Displays`).
    pub fn hosted_card(
        canvases: &Canvases,
        hosted: &Hosted,
        scene: &[[f32; 4]; 3],
    ) -> Option<Self> {
        let [(root_guid, host)] = hosted.via[..] else {
            return None;
        };
        let root = canvases.get(&root_guid)?;
        let card = root
            .ancestors(host)
            .find(|a| matches!(a.kind, WidgetKind::Card))?;
        let layout = root.layout(root.size).into_iter().nth(card.id.index())?;
        Self::card(scene, card, &layout, hosted.layout_size)
    }

    /// The canvas hosted by a card of a ship's HUD root scene (see the
    /// module docs): `card` is the card widget, `layout` its solved layout
    /// in the root scene, `canvas` the hosted canvas's design size. `None`
    /// when the card's rect is not solved.
    ///
    /// `scene` places the root scene in the world: a row-major 3×4
    /// transform whose x, y and z axes are the scene's right, down and away
    /// from the viewer (a projector's `hud_plane` frame in a ship).
    pub fn card(
        scene: &[[f32; 4]; 3],
        card: &Widget,
        layout: &Layout,
        canvas: [f32; 2],
    ) -> Option<Self> {
        let rect = layout.placement.rect()?;
        let column = |j: usize| -> [f32; 3] { std::array::from_fn(|i| scene[i][j]) };
        let metres_per_px = layout.scale[0].abs() / canvas[0].max(f32::EPSILON);
        let x_axis = scale(normalise(column(0)), metres_per_px);
        let y_axis = scale(normalise(column(1)), metres_per_px);
        let centre = add(
            column(3),
            add(
                add(
                    scale(column(0), rect.x + rect.w / 2.0),
                    scale(column(1), rect.y + rect.h / 2.0),
                ),
                scale(column(2), card.frame.z),
            ),
        );
        Some(Self {
            origin: sub(
                centre,
                add(
                    scale(x_axis, canvas[0] / 2.0),
                    scale(y_axis, canvas[1] / 2.0),
                ),
            ),
            x_axis,
            y_axis,
        })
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
        // A projector 0.8 m ahead of the eye, x right, y down, z away; the
        // card 0.1 m towards the eye, so 0.7 m away.
        let scene = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.8],
            [0.0, -1.0, 0.0, 0.0],
        ];
        let camera = Camera::forward_view(60.0, [2560.0, 1440.0]);
        let card = Widget {
            frame: crate::Frame {
                z: -0.1,
                ..crate::Frame::default()
            },
            ..test_widget()
        };
        let layout = Layout {
            placement: crate::Placement::Solved(Rect::new(-0.45, -0.45, 0.9, 0.9)),
            repeat: None,
            scale: [1.0, 1.0],
        };
        let surface = Surface::card(&scene, &card, &layout, [1920.0, 1080.0]).expect("solved");
        let centre = surface
            .project(Rect::new(960.0, 540.0, 0.0, 0.0), &camera)
            .expect("in front");
        assert!(close(centre.x, 1280.0) && close(centre.y, 720.0));
        // 192 dashboard px = 0.1 m at 0.7 m.
        let b = surface
            .project(Rect::new(960.0, 540.0, 192.0, 0.0), &camera)
            .expect("in front");
        assert!(close(b.w, 0.1 / 0.7 * camera.focal()));
    }

    fn test_widget() -> Widget {
        Widget {
            id: crate::WidgetId(0),
            path: String::new(),
            name: String::new(),
            parent: None,
            children: Vec::new(),
            kind: crate::WidgetKind::Card,
            active: true,
            affects_layout: true,
            layer: 0,
            alpha: 1.0,
            frame: crate::Frame::default(),
            flex: None,
            curve: None,
            fill: None,
            style_tags: Vec::new(),
            text: None,
            content: None,
            layout: Layout {
                placement: crate::Placement::Runtime,
                repeat: None,
                scale: [1.0, 1.0],
            },
        }
    }

    #[test]
    fn behind_the_eye_has_no_box() {
        let camera = Camera::forward_view(60.0, [1920.0, 1080.0]);
        assert_eq!(camera.project([0.0, -1.0, 0.0]), None);
    }
}
