//! What places do to the ground around them: they level it, keep it clear of
//! rocks and plants, and open holes in it.

use std::collections::HashMap;

use sc_extract::object_container::{Socpak, XmlNode, decode};
use sc_extract::{AssetSource, Result};
use sc_locations::{Body, InteriorRoot, NestedContainers, Transform, compose, parse_transform};
use tracing::warn;

use crate::planet::{Area, NoisyLeveling, Planet};
use crate::vector::{Vector, cross, dot, length, sub, unit};

/// Side of the cells areas are looked up by, m.
const CELL: f64 = 256.0;
/// An area that reaches further than this is tested everywhere, m.
const WIDE: f64 = 5_000.0;
/// The client tests a thing as a box of so much to each side, m.
const THING: f64 = 2.0;
/// The same for a point of ground cover, m.
const COVER: f64 = 3.0;
/// Entries of a noisy edge, all around.
const NOISE: usize = 100;
/// A round levelling moves the ground this much of the way to its plane.
const TO_PLANE: f64 = 0.998;

/// A box on or in the ground.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroundBox {
    /// Of its middle, in the body's frame, m.
    pub center: [f64; 3],
    /// Its X, Y and Z axes in the body's frame, of length 1.
    pub axes: [[f64; 3]; 3],
    /// From the middle to each side, m.
    pub half: [f64; 3],
}

impl GroundBox {
    /// Where a position is, along the box's axes.
    fn local(&self, position: Vector) -> Vector {
        let from = sub(position, self.center);
        self.axes.map(|axis| dot(axis, from))
    }

    /// Whether a position is inside.
    pub fn holds(&self, position: [f64; 3]) -> bool {
        let at = self.local(position);
        (0..3).all(|i| at[i].abs() <= self.half[i])
    }

    /// Whether it touches the box of `half` metres to each side along the
    /// body's axes around `position`.
    fn touches(&self, position: Vector, half: f64) -> bool {
        let from = sub(position, self.center);
        let apart = |axis: Vector| {
            let own: f64 = (0..3)
                .map(|i| self.half[i] * dot(self.axes[i], axis).abs())
                .sum();
            dot(from, axis).abs() > own + half * axis.iter().map(|c| c.abs()).sum::<f64>()
        };
        let edges = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let crossed = (edges.iter()).flat_map(|e| self.axes.iter().map(|a| cross(*e, *a)));
        !(edges.into_iter().chain(self.axes))
            .chain(crossed)
            .any(apart)
    }
}

/// Pulls the ground around a place onto a plane through it.
#[derive(Debug, Clone)]
struct Leveling {
    center: Vector,
    /// Of the plane.
    up: Vector,
    /// Of the box, or a ball's radius three times.
    half: Vector,
    /// Lower ones come first.
    order: i64,
    /// How fast it fades towards the edge.
    fade: f64,
    /// 1 pulls the ground all the way at the middle only; more, further out.
    strength: f64,
    shape: Shape,
}

#[derive(Debug, Clone)]
enum Shape {
    /// Its radius, or with a noisy edge the change of it all around, and the
    /// two axes that angle is measured from.
    Ball(Option<(Vec<f64>, [Vector; 2])>),
    Box {
        axes: [Vector; 3],
        /// Lowers the ground along the middle, m.
        dish: f64,
    },
}

impl Leveling {
    /// How far it moves the ground at `position` up, m.
    fn lift(&self, position: Vector) -> f64 {
        let from = sub(position, self.center);
        let to_plane = -dot(from, self.up);
        match &self.shape {
            Shape::Ball(noise) => {
                let size = self.half[0];
                let radius = size
                    + noise.as_ref().map_or(0.0, |(noise, across)| {
                        edge_at(noise, turn(across.map(|axis| dot(axis, from))))
                    });
                let far = length(from);
                if far > radius {
                    return 0.0;
                }
                self.share((radius - far) / radius) * to_plane * TO_PLANE
            }
            Shape::Box { axes, dish } => {
                let at = axes.map(|axis| dot(axis, from));
                if (0..3).any(|i| at[i].abs() > self.half[i]) {
                    return 0.0;
                }
                let [long, wide] = if self.half[1] < self.half[0] {
                    [0, 1]
                } else {
                    [1, 0]
                };
                let reach = self.half[0].max(self.half[1]).max(self.half[2]);
                let across = at[wide] / (0.9 * self.half[wide]);
                self.share(((reach - at[long].abs()) / reach).max(0.0)) * to_plane
                    - (0.4 - 0.4 * across * across) * dish
            }
        }
    }

    /// From 1 at the middle to 0 at the edge.
    fn share(&self, inwards: f64) -> f64 {
        (inwards.powf(self.fade * 2.0) * self.strength).clamp(0.0, 1.0)
    }
}

/// The newer kind, only on Nyx I so far: several over one another are mixed.
#[derive(Debug, Clone)]
struct Blend {
    center: Vector,
    up: Vector,
    /// Two axes across `up`.
    across: [Vector; 2],
    noise: Option<Vec<f64>>,
    shape: BlendShape,
}

#[derive(Debug, Clone, Copy)]
enum BlendShape {
    /// Level up to `inner` metres from the middle, untouched from `outer` on.
    Round { inner: f64, outer: f64 },
    /// Level inside a rectangle with rounded corners, untouched from `fade`
    /// metres beside it on.
    Rectangle {
        half: [f64; 2],
        corner: f64,
        fade: f64,
    },
}

impl Blend {
    /// How far it alone would move the ground at `position` up, m, and its
    /// share in that, 0 to 1.
    fn lift(&self, position: Vector) -> (f64, f64) {
        let from = sub(position, self.center);
        let at = self.across.map(|axis| dot(axis, from));
        let noise = |around: f64| (self.noise.as_ref()).map_or(0.0, |n| edge_at(n, around));
        // How far inside the outer edge, and from there to where it is level.
        let (inside, width) = match self.shape {
            BlendShape::Round { inner, outer } => {
                let outer = outer + noise(turn(at));
                (outer - length(from), outer - inner)
            }
            BlendShape::Rectangle { half, corner, fade } => {
                let (beside, around) = beside_rectangle(at, half, corner);
                let fade = fade + noise(around);
                (fade - beside, fade)
            }
        };
        let share = if width <= 1e-6 {
            f64::from(u8::from(inside >= 0.0))
        } else {
            let t = (inside / width).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        (-dot(from, self.up) * TO_PLANE, share)
    }

    fn reach(&self) -> f64 {
        match self.shape {
            BlendShape::Round { outer, .. } => outer,
            BlendShape::Rectangle { half, fade, .. } => half[0].hypot(half[1]) + fade,
        }
    }
}

/// Distance of a point from a rectangle with rounded corners, 0 or less
/// inside, and how far around it that is, 0 to 1 from the lower right corner
/// counter-clockwise.
fn beside_rectangle([x, y]: [f64; 2], half: [f64; 2], corner: f64) -> (f64, f64) {
    use std::f64::consts::FRAC_PI_2;
    let [w, h] = half.map(|h| (h - corner).max(0.0));
    let (dx, dy) = (x.abs() - w, y.abs() - h);
    if dx < 0.0 && dy < 0.0 {
        return (dx.max(dy) - corner, 0.0);
    }
    let bend = corner * FRAC_PI_2;
    let curve = |along: f64, out: f64| along.atan2(out) / FRAC_PI_2 * bend;
    let (right, top) = (x >= 0.0, y >= 0.0);
    let around = match (dx >= 0.0, dy >= 0.0) {
        (true, false) if right => h + y,
        (false, _) if top => 2.0 * h + bend + w - x,
        (true, false) => 3.0 * h + 2.0 * (bend + w) - y,
        (false, _) => 4.0 * h + 3.0 * bend + 3.0 * w + x,
        (true, true) => match (right, top) {
            (true, true) => 2.0 * h + curve(dy, dx),
            (false, true) => 2.0 * (h + w) + bend + curve(dx, dy),
            (false, false) => 4.0 * h + 2.0 * (w + bend) + curve(dy, dx),
            (true, false) => 4.0 * (h + w) + 3.0 * bend + curve(dx, dy),
        },
    };
    let all = 4.0 * (w + h + bend);
    (dx.max(0.0).hypot(dy.max(0.0)) - corner, around / all)
}

/// What an area keeps away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Hole,
    /// Large rocks and plants.
    Large,
    /// Everything that is strewn.
    All,
    /// Nothing that is read here.
    Other,
}

/// All areas of a body.
#[derive(Default)]
pub(crate) struct Sites {
    /// In the order the client applies them.
    levelings: Vec<Leveling>,
    blends: Vec<Blend>,
    areas: Vec<(Kind, GroundBox)>,
    leveling_index: Index,
    blend_index: Index,
    area_index: Index,
}

/// Which areas reach a place, by its direction from the body's centre.
#[derive(Default)]
struct Index {
    radius: f64,
    wide: Vec<u32>,
    cells: HashMap<[i32; 3], Vec<u32>>,
}

impl Index {
    fn new(radius: f64, balls: impl Iterator<Item = (Vector, f64)>) -> Self {
        let mut out = Self {
            radius,
            ..Self::default()
        };
        for (i, (center, reach)) in balls.enumerate() {
            let far = length(center);
            // On the sphere, seen from the body's centre: something small deep
            // below the ground can cover much of it.
            let reach = if far > reach {
                (reach / far).asin() * radius
            } else {
                f64::INFINITY
            };
            if reach > WIDE {
                out.wide.push(i as u32);
                continue;
            }
            let at = unit(center).map(|c| c * radius);
            let [x, y, z] =
                [0, 1, 2].map(|i| Self::line(at[i] - reach)..=Self::line(at[i] + reach));
            for x in x {
                for y in y.clone() {
                    for z in z.clone() {
                        out.cells.entry([x, y, z]).or_default().push(i as u32);
                    }
                }
            }
        }
        out
    }

    fn line(at: f64) -> i32 {
        (at / CELL).floor() as i32
    }

    /// Those that may reach a place in this direction, in order.
    fn near(&self, dir: Vector) -> impl Iterator<Item = usize> + '_ {
        let mut near = (self.cells)
            .get(&dir.map(|c| Self::line(c * self.radius)))
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .peekable();
        let mut wide = self.wide.iter().peekable();
        std::iter::from_fn(move || {
            let first = match (near.peek(), wide.peek()) {
                (Some(a), Some(b)) if a > b => wide.next(),
                (Some(_), _) => near.next(),
                (None, _) => wide.next(),
            };
            first.map(|&i| i as usize)
        })
    }
}

impl Sites {
    /// Every area in the containers a body nests, and those of the planet's
    /// own document.
    pub(crate) fn read(assets: &AssetSource, body: &Body, planet: &Planet) -> Result<Self> {
        let root = InteriorRoot::new(body.container.clone());
        let nested = NestedContainers::read(assets, &[root], f64::INFINITY, |pak, _| {
            Entry::read_all(pak)
        })?;
        let (mut levelings, mut blends) = (Vec::new(), Vec::new());
        let mut areas = Vec::new();
        for container in &nested.containers {
            for entry in nested.contents_of(container).into_iter().flatten() {
                let at = compose(&container.transform, &entry.at);
                match &entry.what {
                    What::Area { kind, half } => areas.push((*kind, GroundBox::new(&at, *half))),
                    What::Leveling(numbers) => levelings.push(numbers.placed(&at)),
                    What::Blend { shape, noise } => blends.push(shape.placed(&at, *noise)),
                }
            }
        }
        areas.extend(planet.areas.iter().map(Area::placed));
        levelings.extend(
            (planet.levelings.iter())
                .filter_map(|l| l.noisy.as_ref())
                .map(|l| l.placed()),
        );
        Ok(Self::new(
            planet.general.sphere.radius,
            levelings,
            blends,
            areas,
        ))
    }

    fn new(
        radius: f64,
        mut levelings: Vec<Leveling>,
        blends: Vec<Blend>,
        areas: Vec<(Kind, GroundBox)>,
    ) -> Self {
        // The larger of two comes later, then the higher.
        levelings.sort_by(|a, b| {
            (a.order.cmp(&b.order))
                .then(length(a.half).total_cmp(&length(b.half)))
                .then(length(a.center).total_cmp(&length(b.center)))
        });
        let balls = |l: &Leveling| match l.shape {
            Shape::Ball(_) => (l.center, l.half[0]),
            Shape::Box { .. } => (l.center, length(l.half)),
        };
        let boxes = |(_, b): &(Kind, GroundBox)| {
            let thing = THING * 3f64.sqrt();
            (b.center, length(b.half) + thing)
        };
        Self {
            leveling_index: Index::new(radius, levelings.iter().map(balls)),
            area_index: Index::new(radius, areas.iter().map(boxes)),
            blend_index: Index::new(radius, blends.iter().map(|b| (b.center, b.reach()))),
            levelings,
            blends,
            areas,
        }
    }

    /// How far places move the ground at `position` up, m, which is in the
    /// direction `dir` from the centre.
    pub(crate) fn lift(&self, dir: Vector, position: Vector) -> f64 {
        let (mut lift, mut at) = (0.0, position);
        for i in self.leveling_index.near(dir) {
            // Each moves what the ones before it left.
            let more = self.levelings[i].lift(at);
            if more != 0.0 {
                lift += more;
                at = std::array::from_fn(|i| position[i] + dir[i] * lift);
            }
        }
        // A share near 1 outweighs all others.
        let (mut sum, mut weights, mut most) = (0.0, 0.0, 0.0f64);
        for i in self.blend_index.near(dir) {
            let (more, share) = self.blends[i].lift(at);
            if share > 0.0 {
                let weight = share / (1.0 - share).max(1e-6);
                sum += more * weight;
                weights += weight;
                most = most.max(share);
            }
        }
        if weights > 1e-6 {
            lift += sum / weights * most;
        }
        lift
    }

    /// Whether the ground at `position` is kept free of large things.
    pub(crate) fn is_clear(&self, position: Vector) -> bool {
        (self.area_index.near(unit(position))).any(|i| {
            let (kind, area) = &self.areas[i];
            *kind != Kind::Other && area.touches(position, THING)
        })
    }

    /// Whether the ground at `position` is kept free of ground cover too.
    pub(crate) fn is_bare(&self, position: Vector) -> bool {
        (self.area_index.near(unit(position))).any(|i| {
            let (kind, area) = &self.areas[i];
            matches!(kind, Kind::Hole | Kind::All) && area.touches(position, COVER)
        })
    }

    pub(crate) fn holes(&self) -> impl Iterator<Item = &GroundBox> {
        let holes = self.areas.iter().filter(|(kind, _)| *kind == Kind::Hole);
        holes.map(|(_, at)| at)
    }
}

/// An area as its container's file lists it, in the container's frame.
struct Entry {
    at: Transform,
    what: What,
}

enum What {
    Area { kind: Kind, half: Vector },
    Leveling(Numbers),
    Blend { shape: BlendShape, noise: [f64; 3] },
}

/// The numbers of a [`Leveling`].
struct Numbers {
    half: Vector,
    order: i64,
    fade: f64,
    strength: f64,
    /// Amount, frequency and seed.
    noise: Option<[f64; 3]>,
    /// Only a box has one.
    dish: Option<f64>,
}

/// The files of a container that list its areas, by the ends of their names.
const AREAS: &str = "/entitycomponentplanetarea.xml";
const LEVELINGS: [&str; 5] = [
    "/entitycomponentsmoothingmodificationobject.xml",
    "/entitycomponentnoisysmoothingmodificationobject.xml",
    "/entitycomponentrectanglemodificationobject.xml",
    "/entitycomponentblendedsmoothingterrainmodifier.xml",
    "/entitycomponentblendedrectanglesmoothingterrainmodifier.xml",
];

impl Entry {
    fn read_all(pak: &mut Socpak) -> Result<Vec<Self>> {
        let mut out = Vec::new();
        for i in 0..pak.len() {
            let name = pak.name(i).unwrap_or_default();
            let name = name.replace('\\', "/").to_ascii_lowercase();
            let is_area = name.ends_with(AREAS);
            if !is_area && !LEVELINGS.iter().any(|l| name.ends_with(l)) {
                continue;
            }
            let Some(list) = decode(&pak.read(i)?)? else {
                continue;
            };
            for entity in list.children_named("Entity") {
                let what = if is_area {
                    What::area(entity)
                } else {
                    What::leveling(entity)
                };
                match what {
                    Some(what) => out.push(Self {
                        at: parse_transform(
                            entity.attr("PivotRelativePos"),
                            entity.attr("PivotRelativeRot"),
                            None,
                        ),
                        what,
                    }),
                    None => warn!(name, "an area that is not understood"),
                }
            }
        }
        Ok(out)
    }
}

impl Area {
    fn placed(&self) -> (Kind, GroundBox) {
        let kind = match self.kind.as_str() {
            "eHole" => Kind::Hole,
            "eExcludeLargeScaleObjects" => Kind::Large,
            "eExcludeAllObjects" => Kind::All,
            _ => Kind::Other,
        };
        let mut at = GroundBox::new(&self.at, [0.0; 3]);
        at.half = at.axes.map(length);
        at.axes = at.axes.map(unit);
        (kind, at)
    }
}

impl NoisyLeveling {
    fn placed(&self) -> Leveling {
        let noise = noisy_edge(self.shape.half[0], [self.noise, self.frequency, self.seed]);
        Leveling {
            center: self.center,
            up: self.up,
            half: self.shape.half,
            order: self.order,
            fade: self.fade,
            strength: self.strength,
            shape: Shape::Ball(Some((noise, around(self.up)))),
        }
    }
}

/// Three numbers, or one three times.
fn size(entity: &XmlNode) -> Option<Vector> {
    let mut parts = entity.attr("size")?.split(',').map(|v| v.trim().parse());
    let first = parts.next()?.ok()?;
    match parts.next() {
        None => Some([first; 3]),
        Some(second) => Some([first, second.ok()?, parts.next()?.ok()?]),
    }
}

impl What {
    fn area(entity: &XmlNode) -> Option<Self> {
        let kind = match entity.attr("areaType")? {
            "0" => Kind::Hole,
            "1" => Kind::Large,
            "2" => Kind::All,
            // Only animals.
            "3" => Kind::Other,
            _ => return None,
        };
        let half = size(entity)?;
        Some(Self::Area { kind, half })
    }

    fn leveling(entity: &XmlNode) -> Option<Self> {
        let number = |key: &str| entity.attr(key)?.parse::<f64>().ok();
        let noise = ["noiseAmount", "noiseFrequency", "seed"].map(number);
        let shape = if let Some(inner) = number("innerRadius") {
            let outer = inner * (1.0 + number("falloff")?);
            Some(BlendShape::Round { inner, outer })
        } else if let Some(x) = number("lengthX") {
            let half = [x / 2.0, number("lengthY")? / 2.0];
            Some(BlendShape::Rectangle {
                half,
                corner: number("cornerRadius")?.clamp(0.0, half[0].min(half[1])),
                fade: number("falloffWidth")?,
            })
        } else {
            None
        };
        if let Some(shape) = shape {
            let [amount, frequency, seed] = noise;
            let noise = [amount?, frequency?, seed?];
            return Some(Self::Blend { shape, noise });
        }
        Some(Self::Leveling(Numbers {
            half: size(entity)?,
            order: entity.attr("sortOrder")?.parse().ok()?,
            fade: number("rollOff")?,
            strength: number("strength")?,
            noise: match noise {
                [Some(amount), Some(frequency), Some(seed)] => Some([amount, frequency, seed]),
                _ => None,
            },
            dish: number("dishEffect"),
        }))
    }
}

impl Numbers {
    fn placed(&self, at: &Transform) -> Leveling {
        let GroundBox { center, axes, .. } = GroundBox::new(at, self.half);
        let (up, shape) = match self.dish {
            Some(dish) => (axes[2], Shape::Box { axes, dish }),
            // Always with the body's own up, however it is placed.
            None => {
                let up = unit(center);
                let noise = self.noise.map(|n| noisy_edge(self.half[0], n));
                (up, Shape::Ball(noise.map(|noise| (noise, around(up)))))
            }
        };
        Leveling {
            center,
            up,
            half: self.half,
            order: self.order,
            fade: self.fade,
            strength: self.strength,
            shape,
        }
    }
}

impl BlendShape {
    fn placed(self, at: &Transform, noise: [f64; 3]) -> Blend {
        let GroundBox { center, axes, .. } = GroundBox::new(at, [0.0; 3]);
        let up = unit(center);
        let (across, size) = match self {
            Self::Round { outer, .. } => (around(up), outer),
            Self::Rectangle { half, .. } => ([axes[0], axes[1]], half[0].min(half[1])),
        };
        Blend {
            center,
            up,
            across,
            noise: (noise[0] != 0.0).then(|| noisy_edge(size, noise)),
            shape: self,
        }
    }
}

/// How much smaller a noisy ball is all around, m.
fn noisy_edge(radius: f64, [amount, frequency, seed]: [f64; 3]) -> Vec<f64> {
    (0..NOISE)
        .map(|i| {
            let x = i as f64 * frequency * 0.01 + seed;
            // The client subtracts pi, so it never gets larger.
            let wave = (5.0 * x).sin() + (std::f64::consts::TAU * x).sin() - std::f64::consts::PI;
            wave * radius * amount * 0.1
        })
        .collect()
}

/// The noise at a share of the way around, 0 to 1.
fn edge_at(noise: &[f64], around: f64) -> f64 {
    let at = around * NOISE as f64;
    let [a, b] = [0, 1].map(|next| noise[(at.floor() as usize + next) % NOISE]);
    a + (b - a) * at.fract()
}

/// The direction of a point as a share of a full turn, 0 to 1.
fn turn([x, y]: [f64; 2]) -> f64 {
    y.atan2(x) / std::f64::consts::TAU + 0.5
}

/// The two axes the client measures angles around `up` from.
pub(crate) fn around(up: Vector) -> [Vector; 2] {
    let side = [up[2], -up[0], up[1]];
    let along = dot(side, up);
    let x = unit(std::array::from_fn(|i| side[i] - along * up[i]));
    [x, cross(x, up)]
}

impl GroundBox {
    fn new(at: &Transform, half: Vector) -> Self {
        Self {
            center: at.map(|row| row[3]),
            axes: [0, 1, 2].map(|axis| at.map(|row| row[axis])),
            half,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RADIUS: f64 = 100_000.0;

    #[test]
    fn a_small_area_near_the_centre_takes_no_cells() {
        let balls = [([964.0, 0.0, 0.0], 98.0), ([RADIUS, 0.0, 0.0], 98.0)];
        let index = Index::new(RADIUS, balls.into_iter());
        assert_eq!(index.wide, [0]);
        assert!(index.cells.len() <= 8, "{}", index.cells.len());
        assert_eq!(index.near([1.0, 0.0, 0.0]).collect::<Vec<_>>(), [0, 1]);
        assert_eq!(index.near([0.0, 1.0, 0.0]).collect::<Vec<_>>(), [0]);
    }

    fn sites(numbers: &[Numbers], areas: Vec<(Kind, GroundBox)>) -> Sites {
        // Ten metres over the ground, at the equator, X up.
        let at = [
            [0.0, 0.0, 1.0, RADIUS + 10.0],
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
        ];
        let levelings = numbers.iter().map(|n| n.placed(&at)).collect();
        Sites::new(RADIUS, levelings, Vec::new(), areas)
    }

    fn numbers(half: Vector, strength: f64, dish: Option<f64>) -> Numbers {
        Numbers {
            half,
            order: 0,
            fade: 1.0,
            strength,
            noise: None,
            dish,
        }
    }

    fn lift(sites: &Sites, east: f64) -> f64 {
        let at = [RADIUS, east, 0.0];
        sites.lift(unit(at), at)
    }

    #[test]
    fn ground_rises_to_the_plane_and_fades_out() {
        let ball = sites(&[numbers([50.0; 3], 1.0, None)], Vec::new());
        // 10 m below the middle of a ball of 50 m.
        assert!((lift(&ball, 0.0) - 0.8 * 0.8 * 9.98).abs() < 1e-6);
        assert!(lift(&ball, 20.0) > lift(&ball, 40.0));
        assert_eq!(lift(&ball, 50.0), 0.0);

        let flat = sites(&[numbers([30.0, 20.0, 15.0], 100.0, Some(0.0))], Vec::new());
        assert!((lift(&flat, 0.0) - 10.0).abs() < 1e-6);
        assert!((lift(&flat, 20.0) - 10.0).abs() < 0.01);
        assert_eq!(lift(&flat, 31.0), 0.0);
    }

    #[test]
    fn a_second_leveling_starts_from_the_first() {
        let one = numbers([50.0; 3], 100.0, None);
        let two = numbers([60.0; 3], 100.0, None);
        let both = sites(&[two, one], Vec::new());
        assert!((lift(&both, 0.0) - 10.0).abs() < 0.001);
    }

    #[test]
    fn blends_mix_by_how_far_inside_a_point_is() {
        let round = BlendShape::Round {
            inner: 10.0,
            outer: 18.0,
        };
        let at = |up: f64, east: f64| {
            let at = [
                [0.0, 0.0, 1.0, RADIUS + up],
                [1.0, 0.0, 0.0, east],
                [0.0, 1.0, 0.0, 0.0],
            ];
            round.placed(&at, [0.0; 3])
        };
        let one = Sites::new(RADIUS, Vec::new(), vec![at(1.0, 0.0)], Vec::new());
        assert!((lift(&one, 0.0) - TO_PLANE).abs() < 1e-6);
        assert!((lift(&one, 14.0) - TO_PLANE / 2.0).abs() < 0.02);
        assert_eq!(lift(&one, 19.0), 0.0);
        let two = vec![at(1.0, 0.0), at(3.0, 0.0)];
        let two = Sites::new(RADIUS, Vec::new(), two, Vec::new());
        assert!((lift(&two, 0.0) - 2.0 * TO_PLANE).abs() < 1e-6);
    }

    /// Once around, without a jump and evenly.
    #[test]
    fn the_way_around_a_rectangle_is_even() {
        let (half, corner) = ([20.0, 10.0], 4.0);
        let around = |x, y| beside_rectangle([x, y], half, corner);
        let bend = 2.0 * std::f64::consts::PI;
        let all = 4.0 * (16.0 + 6.0 + bend);
        assert_eq!(around(25.0, 0.0), (5.0, 6.0 / all));
        assert_eq!(around(0.0, 0.0).0, -10.0);
        for (x, y, metres) in [
            (20.0, 6.0, 12.0),
            (16.0, 10.0, 12.0 + bend),
            (-16.0, 10.0, 44.0 + bend),
            (-20.0, 6.0, 44.0 + 2.0 * bend),
            (-20.0, -6.0, 56.0 + 2.0 * bend),
            (-16.0, -10.0, 56.0 + 3.0 * bend),
            (16.0, -10.0, 88.0 + 3.0 * bend),
        ] {
            let (beside, share) = around(x, y);
            assert!(beside.abs() < 1e-9, "{x} {y}: {beside}");
            assert!(
                (share * all - metres).abs() < 0.01,
                "{x} {y}: {}",
                share * all
            );
        }
    }

    #[test]
    fn a_noisy_edge_only_shrinks() {
        let edge = noisy_edge(60.0, [0.1, 10.0, 17.0]);
        assert_eq!(edge.len(), NOISE);
        assert!(edge.iter().all(|e| (-3.1..-0.68).contains(e)), "{edge:?}");
    }

    #[test]
    fn a_thing_beside_a_box_touches_it() {
        let turned = GroundBox {
            center: [RADIUS, 0.0, 0.0],
            axes: [
                unit([0.0, 1.0, 1.0]),
                unit([0.0, -1.0, 1.0]),
                [1.0, 0.0, 0.0],
            ],
            half: [10.0, 10.0, 5.0],
        };
        let clear = sites(&[], vec![(Kind::Large, turned)]);
        // Its corner points east, at 14.1 m; the thing's own side adds 2 m.
        assert!(clear.is_clear([RADIUS, 16.0, 0.0]));
        assert!(!clear.is_clear([RADIUS, 16.3, 0.0]));
        assert!(!clear.is_clear([RADIUS + 7.1, 0.0, 0.0]));
        // Beside its slanted side the boxes' corners meet sooner than that.
        assert!(!clear.is_clear([RADIUS, 11.0, 7.4]));
        assert!(!clear.is_bare([RADIUS, 0.0, 0.0]), "grass still grows");
    }
}
