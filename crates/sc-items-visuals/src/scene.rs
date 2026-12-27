//! An item assembled for drawing: its own geometry and, recursively, what is
//! attached to it, each part with the geometry variant, material and palette
//! the game would pick for it there.
//!
//! [`Visuals::scene`] walks the recipes: a `.cdf` assembly becomes its parts,
//! a port puts the attached item on a bone or helper (or, for a skinned port,
//! on this item's skeleton), and the variant tags follow the game's rules:
//!
//! - an item on its own is the stored prop (`<Body> inventoryStoredEntity`);
//! - an item worn on a body, directly or through a parent, is the
//!   body-fitted variant (`<Body>` only);
//! - the parent port's `Flags` are variant tags too (a player head's
//!   `Eyes_ItemPort` says `Protos_Head`, picking the eyes' head variant);
//! - worn headgear picks the hair and beard that fit under it, wherever on
//!   the character it sits ([`Headwear`](crate::Headwear)). A hair variant
//!   that names no geometry (some `hatHair` ones) keeps the hair as
//!   it is; whether the game hides it instead is not known.
//!
//! Reading `.cdf` files is the caller's (a closure over
//! `sc_extract::CharacterDefinition::read`), so this stays free of I/O;
//! what cannot be resolved is reported as [`SceneNote`]s, not errors.

use std::borrow::Cow;

use sc_extract::{AttachmentKind, CharacterDefinition, Guid, Material, RecordCollection};
use serde::{Deserialize, Serialize};

use crate::{LoadoutEntry, Palette, Palettes, Visual, Visuals};

/// The body an item is shown for. Armor and clothing pick their geometry
/// variant by it; the game binds it at runtime from the player's character,
/// and tags only select variants that ask for them, so other items are
/// unaffected.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Body {
    #[default]
    Female,
    Male,
}

impl Body {
    /// The variant tag (`Female` / `Male`).
    pub fn tag(self) -> &'static str {
        match self {
            Body::Female => "Female",
            Body::Male => "Male",
        }
    }
}

/// An item actually attached at a port (an inventory's), replacing the
/// default loadout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Attached {
    /// The parent's port, by name (case-insensitive, as the game matches).
    pub port: String,
    pub item: Guid,
    /// What is attached to it in turn; `None` takes its default loadout.
    pub children: Option<Vec<Attached>>,
}

/// An assembled item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub root: Part,
    /// What could not be resolved; the scene draws without it.
    pub notes: Vec<SceneNote>,
}

impl Scene {
    /// A character: a bare `.chr` skeleton with nothing of its own to draw
    /// (the player actor), its body skinned on.
    pub fn is_character(&self) -> bool {
        self.root.pieces.is_empty()
            && self
                .root
                .skeleton
                .as_deref()
                .is_some_and(|s| s.to_ascii_lowercase().ends_with(".chr"))
    }

    /// Give every part whose record names no palette the one the client
    /// draws it with: its material's ([`Palettes::of_material`]). Many
    /// tinted parts need it (a ship's turrets, doors and components); without
    /// it their `PaletteTint` layers have no colour. `read` gives the material of a
    /// piece, so a renderer can hand over those it has loaded anyway; a part
    /// it answers `None` for is left as it is.
    ///
    /// ```no_run
    /// use sc_extract::{AssetSource, Material};
    /// use sc_items_visuals::{Palettes, Scene};
    ///
    /// fn fill(scene: &mut Scene, palettes: &Palettes, assets: &AssetSource) {
    ///     scene.fill_palettes(palettes, |piece| match &piece.material {
    ///         Some(path) => Material::read(assets, path).ok(),
    ///         None => Material::of_geometry(assets, &piece.geometry).ok()?,
    ///     });
    /// }
    /// ```
    pub fn fill_palettes(
        &mut self,
        palettes: &Palettes,
        mut read: impl FnMut(&Piece) -> Option<Material>,
    ) {
        let mut parts = vec![&mut self.root];
        while let Some(part) = parts.pop() {
            if part.palette.is_none()
                && let Some(material) = part.palette_from.as_ref().and_then(&mut read)
            {
                part.palette = palettes.of_material(&material);
            }
            parts.extend(part.attachments.iter_mut().map(|a| &mut a.part));
        }
    }
}

/// One item (or one part of a `.cdf` assembly) and what hangs on it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Part {
    /// The item record; `None` for a `.cdf` part that is no item.
    pub item: Option<Guid>,
    /// For a `.cdf` part: its attachment name (`AName`).
    pub cdf_attachment: Option<String>,
    /// Geometry drawn at the part's origin.
    pub pieces: Vec<Piece>,
    /// The `.chr` whose bones the attachments name (inherited by skinned
    /// children that have none); without one they name geometry nodes.
    pub skeleton: Option<String>,
    pub attachments: Vec<Attachment>,
    /// The tint palette its materials' `PaletteTint` layers read. `None`
    /// when the record names none; [`Scene::fill_palettes`] then takes the
    /// material's.
    pub palette: Option<Palette>,
    /// Without a [`palette`](Self::palette): the piece whose material names
    /// it. For a `.cdf` assembly, all of whose parts share one palette, that
    /// is the assembly with the material its record sets; `None` when the
    /// record sets none, since which part's material counts then is not
    /// known.
    #[serde(default)]
    pub palette_from: Option<Piece>,
}

/// A geometry file with the material to draw it with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Piece {
    /// `.cgf` / `.cga` / `.skin` path in `Data.p4k`.
    pub geometry: String,
    /// `.mtl`; `None` keeps the geometry's own `MtlName`.
    pub material: Option<String>,
}

/// Where a child part sits on its parent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Attachment {
    /// The parent's bone or geometry node; `None` when the child is skinned
    /// to the parent's skeleton and so sits at its origin in bind pose (a
    /// body's head, a head's hair, worn armor).
    ///
    /// Some ship ports name what the hull does not have, often the ship by
    /// another record's name (the Liberator's relays `anvil_liberator`).
    /// Their `offset` is from the parent's origin: the Liberator's garage
    /// relay is then 13 cm from the hull's own node for it.
    pub bone: Option<String>,
    /// Offset from the bone.
    pub offset: Offset,
    /// The child's own helper (bone or node) that meets the bone instead of
    /// its origin (`ItemOffsetHelperName`).
    pub item_helper: Option<String>,
    /// The parent's port the child is attached to, as the loadout names it;
    /// `None` for a `.cdf` part. Joined with `/` from the root, this is the
    /// port path loadout data uses (`turret/gimbal/gun`).
    #[serde(default)]
    pub port: Option<String>,
    pub part: Part,
}

/// A rigid offset: position, then rotation as a quaternion `(x, y, z, w)`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Offset {
    pub position: [f32; 3],
    pub rotation: [f32; 4],
}

impl Default for Offset {
    fn default() -> Self {
        Self {
            position: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
        }
    }
}

/// Something [`Visuals::scene`] left out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum SceneNote {
    /// The item has no geometry for the requested tags.
    NoGeometry { item: Guid },
    /// The `.cdf` could not be read.
    CdfUnreadable { path: String, reason: String },
    /// A `.cdf` attachment of a kind not assembled (`CA_FACE`, `CA_PROX`, a
    /// bone attachment without a bone).
    CdfAttachmentSkipped { path: String, attachment: String },
    /// The parent has no port by that name, or it names no helper.
    NoPort { item: Guid, port: String },
    /// Attachments nested deeper than [`MAX_DEPTH`] were dropped.
    TooDeep { item: Guid },
}

/// Nesting limit for attached items (player → body → armor core → backpack
/// → rifle → scope is five).
pub const MAX_DEPTH: usize = 10;

/// How a part is shown: for which body, whether it is worn, and the parent
/// port's flags.
#[derive(Debug, Clone, Copy)]
struct Fit<'a> {
    body: Body,
    worn: bool,
    port_flags: &'a str,
    /// The tags of the character's headgear, space-separated.
    headwear: &'a str,
}

impl<'a> Fit<'a> {
    /// The variant tags: the stored prop on its own, the body-fitted
    /// variant when worn (with what the headgear asks for), plus the port's
    /// flags.
    fn tags(self) -> Vec<&'a str> {
        let mut tags = vec![self.body.tag()];
        tags.push(if self.worn {
            self.headwear
        } else {
            "inventoryStoredEntity"
        });
        tags.push(self.port_flags);
        tags
    }
}

impl Visuals {
    /// The item `item` assembled for drawing. `attached` replaces its
    /// default loadout (an inventory's real attachments, recursively);
    /// `None` keeps the default. `read_cdf` reads a `.cdf` assembly by path.
    /// `None` when the item has no geometry of its own.
    ///
    /// ```no_run
    /// use sc_extract::{AssetConfig, AssetData, AssetSource, CharacterDefinition, Datacore, Guid};
    /// use sc_items::Items;
    /// use sc_items_visuals::{Body, Palettes, Visuals};
    ///
    /// let install = sc_discovery::discover_primary()?;
    /// let assets = AssetSource::from_install(&install)?;
    /// let data = AssetData::extract(&assets, &AssetConfig::standard())?;
    /// let datacore = Datacore::parse(&assets, &data)?;
    /// let items = Items::build(datacore.records());
    /// let visuals = Visuals::build(&datacore, &items);
    /// let palettes = Palettes::build(&datacore);
    /// let guid: Guid = "ab9a5e4a-0000-0000-0000-000000000000".parse()?;
    /// let scene = visuals.scene(&palettes, &guid, None, Body::Female, |path| {
    ///     CharacterDefinition::read(&assets, path).map_err(|e| e.to_string())
    /// });
    /// if let Some(scene) = scene {
    ///     println!("{} attachments, {} notes", scene.root.attachments.len(), scene.notes.len());
    /// }
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn scene(
        &self,
        palettes: &Palettes,
        item: &Guid,
        attached: Option<&[Attached]>,
        body: Body,
        mut read_cdf: impl FnMut(&str) -> Result<CharacterDefinition, String>,
    ) -> Option<Scene> {
        let mut notes = Vec::new();
        let mut headwear = Vec::new();
        self.headwear_tags(item, attached, false, 0, &mut headwear);
        let headwear = headwear.join(" ");
        let fit = Fit {
            body,
            worn: false,
            port_flags: "",
            headwear: &headwear,
        };
        let mut b = Assembly {
            visuals: self,
            palettes,
            read_cdf: &mut read_cdf,
            notes: &mut notes,
        };
        let mut root = b.part(item, attached, fit, 0, &[])?;
        share_skeleton(&mut root, None);
        Some(Scene { root, notes })
    }

    /// The entity `item` with what is installed on it, as installed: a
    /// vehicle and its loadout. Unlike [`Visuals::scene`] nothing is the
    /// stored prop (no `inventoryStoredEntity` variants). `extra_ports` are
    /// attach points the record does not give, used for a port it lacks or
    /// whose definition names no helper (a vehicle's hull-XML hardpoints,
    /// built by the caller);
    /// `attached` is what sits in its ports, recursively (`None` children
    /// take the item's default loadout).
    pub fn mounted_scene(
        &self,
        palettes: &Palettes,
        item: &Guid,
        extra_ports: &[crate::Port],
        attached: &[Attached],
        mut read_cdf: impl FnMut(&str) -> Result<CharacterDefinition, String>,
    ) -> Option<Scene> {
        let mut notes = Vec::new();
        let fit = Fit {
            body: Body::default(),
            worn: true,
            port_flags: "",
            headwear: "",
        };
        let mut b = Assembly {
            visuals: self,
            palettes,
            read_cdf: &mut read_cdf,
            notes: &mut notes,
        };
        let mut root = b.part(item, Some(attached), fit, 0, extra_ports)?;
        share_skeleton(&mut root, None);
        Some(Scene { root, notes })
    }

    /// The hair and beard tags of the headgear worn below `item`, walked as
    /// [`Assembly::part`] does.
    fn headwear_tags<'a>(
        &'a self,
        item: &Guid,
        attached: Option<&[Attached]>,
        worn: bool,
        depth: usize,
        tags: &mut Vec<&'a str>,
    ) {
        let Some(visual) = self.get(item) else { return };
        if worn {
            tags.extend(visual.headwear.iter().flat_map(|h| h.tags()));
        }
        if depth >= MAX_DEPTH {
            return;
        }
        for c in children(visual, attached).iter() {
            if let Some((port, _)) = attach_point(visual, &[], &c.port) {
                let worn = worn || port.skinned;
                self.headwear_tags(&c.item, c.children.as_deref(), worn, depth + 1, tags);
            }
        }
    }
}

struct Assembly<'a, F> {
    visuals: &'a Visuals,
    palettes: &'a Palettes,
    read_cdf: &'a mut F,
    notes: &'a mut Vec<SceneNote>,
}

impl<F: FnMut(&str) -> Result<CharacterDefinition, String>> Assembly<'_, F> {
    fn part(
        &mut self,
        guid: &Guid,
        attached: Option<&[Attached]>,
        fit: Fit,
        depth: usize,
        extra_ports: &[crate::Port],
    ) -> Option<Part> {
        let visual = self.visuals.get(guid)?;
        let Some(look) = visual.look(&fit.tags()) else {
            self.notes.push(SceneNote::NoGeometry { item: *guid });
            return None;
        };
        let palette = look.palette.as_ref();
        let palette = palette.and_then(|p| self.palettes.resolve(p)).cloned();
        let lower = look.geometry.to_ascii_lowercase();
        let assembled = lower.ends_with(".cdf") || lower.ends_with(".chr");
        let names_palette = palette.is_none() && (look.material.is_some() || !assembled);
        let mut part = Part {
            item: Some(*guid),
            cdf_attachment: None,
            pieces: Vec::new(),
            skeleton: None,
            attachments: Vec::new(),
            palette,
            palette_from: names_palette.then(|| Piece {
                geometry: look.geometry.clone(),
                material: look.material.clone(),
            }),
        };
        if lower.ends_with(".cdf") {
            self.assembly(&mut part, &look.geometry, look.material.as_deref());
        } else if lower.ends_with(".chr") {
            // A bare skeleton (the player actor): nothing to draw itself;
            // its skinned children (the body) take its bones.
            part.skeleton = Some(look.geometry.clone());
        } else {
            part.pieces.push(Piece {
                geometry: look.geometry.clone(),
                material: look.material.clone(),
            });
        }

        if depth >= MAX_DEPTH {
            self.notes.push(SceneNote::TooDeep { item: *guid });
            return Some(part);
        }
        for c in children(visual, attached).iter() {
            // Items without geometry (sensors, controllers) are not drawn.
            if self.visuals.get(&c.item).is_none() {
                continue;
            }
            let Some((port, bone)) = attach_point(visual, extra_ports, &c.port) else {
                self.notes.push(SceneNote::NoPort {
                    item: *guid,
                    port: c.port.clone(),
                });
                continue;
            };
            let child_fit = Fit {
                worn: fit.worn || port.skinned,
                port_flags: &port.flags,
                ..fit
            };
            if let Some(p) = self.part(&c.item, c.children.as_deref(), child_fit, depth + 1, &[]) {
                part.attachments.push(Attachment {
                    bone,
                    offset: Offset {
                        position: port.offset.position,
                        rotation: ang3_quaternion(port.offset.rotation),
                    },
                    item_helper: port.item_offset_helper.clone(),
                    port: Some(c.port.clone()),
                    part: p,
                });
            }
        }
        Some(part)
    }

    /// A `.cdf` assembly's model and parts, into `part`.
    fn assembly(&mut self, part: &mut Part, path: &str, skin_material: Option<&str>) {
        let cdf = match (self.read_cdf)(path) {
            Ok(c) => c,
            Err(reason) => {
                self.notes.push(SceneNote::CdfUnreadable {
                    path: path.to_string(),
                    reason,
                });
                return;
            }
        };
        // A skin's material replaces the assembly's own parts' materials
        // (those from the `.cdf`'s folder); a part from elsewhere (a
        // cartridge from `ammo/`) keeps its own, as does a part without one
        // (its geometry's MtlName). Verified on the P4-AR "Star Kitten".
        let folder = parent_folder(path);
        let material = |m: &Option<String>| match (skin_material, m) {
            (Some(skin), Some(m)) if parent_folder(m) == folder => Some(skin.to_string()),
            _ => m.clone(),
        };
        if cdf.model.to_ascii_lowercase().ends_with(".chr") {
            part.skeleton = Some(cdf.model.clone());
        } else {
            part.pieces.push(Piece {
                geometry: cdf.model.clone(),
                material: skin_material.map(str::to_string),
            });
        }
        for a in &cdf.attachments {
            let Some(binding) = &a.binding else { continue };
            let piece = Piece {
                geometry: binding.clone(),
                material: material(&a.material),
            };
            match (&a.kind, &a.bone) {
                (AttachmentKind::Skin, _) => part.pieces.push(piece),
                (AttachmentKind::Bone, Some(bone)) => part.attachments.push(Attachment {
                    bone: Some(bone.clone()),
                    offset: Offset {
                        position: a.position,
                        // `RelRotation` is (w, x, y, z).
                        rotation: [a.rotation[1], a.rotation[2], a.rotation[3], a.rotation[0]],
                    },
                    item_helper: None,
                    port: None,
                    part: Part {
                        item: None,
                        cdf_attachment: Some(a.name.clone()),
                        pieces: vec![piece],
                        skeleton: None,
                        attachments: Vec::new(),
                        palette: part.palette.clone(),
                        palette_from: part.palette_from.clone(),
                    },
                }),
                _ => self.notes.push(SceneNote::CdfAttachmentSkipped {
                    path: path.to_string(),
                    attachment: a.name.clone(),
                }),
            }
        }
    }
}

/// The port named `name` and the bone its child goes on: `None` for a
/// skinned port; a non-skinned port without a helper has no attach point.
fn attach_point<'v>(
    visual: &'v Visual,
    extra: &'v [crate::Port],
    name: &str,
) -> Option<(&'v crate::Port, Option<String>)> {
    let port = visual
        .port(name)
        .filter(|p| p.skinned || p.helper.is_some())
        .or_else(|| extra.iter().find(|p| p.name.eq_ignore_ascii_case(name)))?;
    if port.skinned {
        return Some((port, None));
    }
    Some((port, Some(port.helper.clone()?)))
}

/// Give every skinned part its parent's skeleton when it has none of its
/// own: a worn armor core's ports name the body's bones
/// (`magazine_attach_1_override`), and the body takes the player actor's.
fn share_skeleton(part: &mut Part, inherited: Option<&str>) {
    if part.skeleton.is_none() {
        part.skeleton = inherited.map(str::to_string);
    }
    let skeleton = part.skeleton.clone();
    for a in &mut part.attachments {
        let pass = if a.bone.is_none() {
            skeleton.as_deref()
        } else {
            None
        };
        share_skeleton(&mut a.part, pass);
    }
}

/// What sits in an item's ports: `attached`, or its default loadout.
fn children<'a>(visual: &Visual, attached: Option<&'a [Attached]>) -> Cow<'a, [Attached]> {
    match attached {
        Some(a) => Cow::Borrowed(a),
        None => Cow::Owned(default_attached(&visual.default_loadout)),
    }
}

fn default_attached(loadout: &[LoadoutEntry]) -> Vec<Attached> {
    loadout
        .iter()
        .filter_map(|e| {
            Some(Attached {
                port: e.port.clone(),
                item: e.item?,
                children: (!e.children.is_empty()).then(|| default_attached(&e.children)),
            })
        })
        .collect()
}

/// CryEngine `Ang3` degrees (rotation = Rz · Ry · Rx) as a quaternion
/// `(x, y, z, w)`.
pub fn ang3_quaternion([x, y, z]: [f32; 3]) -> [f32; 4] {
    let (sx, cx) = (x.to_radians() / 2.0).sin_cos();
    let (sy, cy) = (y.to_radians() / 2.0).sin_cos();
    let (sz, cz) = (z.to_radians() / 2.0).sin_cos();
    [
        sx * cy * cz - cx * sy * sz,
        cx * sy * cz + sx * cy * sz,
        cx * cy * sz - sx * sy * cz,
        cx * cy * cz + sx * sy * sz,
    ]
}

/// A p4k path's folder, lower-cased, `/`-separated, without a `Data/`
/// prefix.
fn parent_folder(path: &str) -> String {
    let p = path.replace('\\', "/").to_ascii_lowercase();
    let p = p.strip_prefix("data/").unwrap_or(&p);
    p.rsplit_once('/')
        .map_or(String::new(), |(dir, _)| dir.to_string())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use sc_extract::generated::EHeadWearHair;

    use super::*;
    use crate::{GeometryNode, Headwear, Port, Transform};

    #[test]
    fn stored_items_ask_for_the_prop_worn_ones_for_the_body_variant() {
        let fit = Fit {
            body: Body::Male,
            worn: false,
            port_flags: "",
            headwear: "snoopy_cap",
        };
        assert_eq!(fit.tags(), ["Male", "inventoryStoredEntity", ""]);
        let worn = Fit {
            worn: true,
            port_flags: "Protos_Head",
            ..fit
        };
        assert_eq!(worn.tags(), ["Male", "snoopy_cap", "Protos_Head"]);
    }

    #[test]
    fn ang3_turns_about_z_then_y_then_x() {
        let q = ang3_quaternion([0.0, 0.0, 90.0]);
        let h = std::f32::consts::FRAC_1_SQRT_2;
        for (a, b) in q.iter().zip([0.0, 0.0, h, h]) {
            assert!((a - b).abs() < 1e-6, "{q:?}");
        }
        assert_eq!(ang3_quaternion([0.0; 3]), [0.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn folders_compare_without_data_prefix_or_case() {
        assert_eq!(
            parent_folder("Data\\Objects\\Weapons\\P4AR.cdf"),
            parent_folder("objects/weapons/p4ar_mat.mtl")
        );
        assert_eq!(parent_folder("file.mtl"), "");
    }

    fn guid(n: u8) -> Guid {
        Guid::from_bytes([n; 16])
    }

    /// An item with these skinned ports, and a variant per tag.
    fn item(name: &str, variants: &[&str], ports: &[&str], headwear: Option<Headwear>) -> Visual {
        let node = |tags: &str, variants| GeometryNode {
            tags: tags.into(),
            geometry: Some(format!("{name}{tags}.skin")),
            material: None,
            palette: None,
            variants,
        };
        Visual {
            tags: Vec::new(),
            geometry: Some(node(
                "",
                variants.iter().map(|t| node(t, Vec::new())).collect(),
            )),
            material: None,
            geometry_tags: String::new(),
            ports: ports
                .iter()
                .map(|p| Port {
                    name: p.to_string(),
                    helper: None,
                    offset: Transform::default(),
                    item_offset_helper: None,
                    skinned: true,
                    flags: String::new(),
                })
                .collect(),
            default_loadout: Vec::new(),
            grid: None,
            animation_database: None,
            seat: None,
            headwear,
        }
    }

    /// The helmet hangs on the suit, the hair on the head: the tags still
    /// reach it.
    #[test]
    fn worn_headgear_picks_the_hair_and_beard_under_it() {
        let helmet = Headwear {
            hair: EHeadWearHair::snoopy_cap,
            masks_facial_hair: true,
        };
        let (body, head, hair, beard, suit, hat) =
            (guid(1), guid(2), guid(3), guid(4), guid(5), guid(6));
        let visuals = Visuals {
            by_guid: HashMap::from([
                (body, item("body", &[], &["head", "suit"], None)),
                (head, item("head", &[], &["hair", "beard"], None)),
                (hair, item("hair", &["hatHair", "snoopy_cap"], &[], None)),
                (beard, item("beard", &["maskFacialHair"], &[], None)),
                (suit, item("suit", &[], &["helmet"], None)),
                (hat, item("hat", &[], &[], Some(helmet))),
            ]),
        };
        let on = |port: &str, item, children| Attached {
            port: port.into(),
            item,
            children: Some(children),
        };
        let drawn = |hats: Vec<Attached>| {
            let face = vec![on("hair", hair, vec![]), on("beard", beard, vec![])];
            let worn = [on("head", head, face), on("suit", suit, hats)];
            let scene = visuals
                .scene(&Palettes::default(), &body, Some(&worn), Body::Male, |_| {
                    Err("no files".into())
                })
                .unwrap();
            let face = &scene.root.attachments[0].part.attachments;
            [0, 1].map(|i| face[i].part.pieces[0].geometry.clone())
        };
        assert_eq!(drawn(vec![]), ["hair.skin", "beard.skin"]);
        assert_eq!(
            drawn(vec![on("helmet", hat, vec![])]),
            ["hairsnoopy_cap.skin", "beardmaskFacialHair.skin"]
        );
    }

    fn part(skeleton: Option<&str>, attachments: Vec<Attachment>) -> Part {
        Part {
            item: None,
            cdf_attachment: None,
            pieces: Vec::new(),
            skeleton: skeleton.map(Into::into),
            attachments,
            palette: None,
            palette_from: None,
        }
    }

    fn attach(bone: Option<&str>, part: Part) -> Attachment {
        Attachment {
            bone: bone.map(Into::into),
            offset: Offset::default(),
            item_helper: None,
            port: None,
            part,
        }
    }

    #[test]
    fn a_part_without_a_palette_takes_its_materials() {
        let piece = |geometry: &str| Piece {
            geometry: geometry.into(),
            material: None,
        };
        let from = |geometry: &str| Part {
            palette_from: Some(piece(geometry)),
            ..part(None, vec![])
        };
        let mut scene = Scene {
            root: part(
                None,
                vec![
                    attach(None, from("known.cga")),
                    attach(None, from("unread.cga")),
                ],
            ),
            notes: Vec::new(),
        };
        let mut asked = Vec::new();
        scene.fill_palettes(&Palettes::default(), |p| {
            asked.push(p.geometry.clone());
            None
        });
        asked.sort();
        assert_eq!(asked, ["known.cga", "unread.cga"]);
        assert!(
            scene
                .root
                .attachments
                .iter()
                .all(|a| a.part.palette.is_none())
        );
    }

    #[test]
    fn skinned_children_inherit_the_skeleton_bone_children_do_not() {
        let mut root = part(
            Some("actor.chr"),
            vec![
                attach(None, part(None, vec![attach(None, part(None, vec![]))])),
                attach(Some("hand"), part(None, vec![])),
            ],
        );
        share_skeleton(&mut root, None);
        let body = &root.attachments[0].part;
        assert_eq!(body.skeleton.as_deref(), Some("actor.chr"));
        assert_eq!(
            body.attachments[0].part.skeleton.as_deref(),
            Some("actor.chr")
        );
        assert_eq!(root.attachments[1].part.skeleton, None);
    }
}
