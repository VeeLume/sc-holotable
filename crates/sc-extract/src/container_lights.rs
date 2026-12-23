//! The lamps and reflection probes an object container places.
//!
//! They are `EntityComponentLight` and `EntityComponentEnvironmentLight`
//! components in a `.soc`'s entity tree: on `Light` / `EnvironmentLight`
//! entities of their own, or baked into a light group (`BakedInLights`),
//! whose entity carries them. Values are as authored, and one the file leaves
//! out is the component's default (older files write only what differs from
//! it). Which lamps matter somewhere, and how to draw them, is the caller's.
//!
//! ```no_run
//! use sc_extract::{AssetSource, ContainerLights, Socpak, object_container};
//!
//! let install = sc_discovery::discover_primary()?;
//! let assets = AssetSource::from_install(&install)?;
//! let path = "objectcontainers/pu/hangars/selfland/hangar_selfland_single.socpak";
//! let mut pak = Socpak::open(assets.read_data(path)?)?;
//! for i in 0..pak.len() {
//!     if !pak.name(i).is_some_and(|n| n.ends_with(".soc")) {
//!         continue;
//!     }
//!     if let Some(root) = object_container::decode(&pak.read(i)?)? {
//!         let lights = ContainerLights::read(&root);
//!         for lamp in lights.lamps.iter().filter(|l| l.default.intensity > 0.0) {
//!             println!("{} {:?} at {:?}", lamp.name, lamp.kind, lamp.position);
//!         }
//!     }
//! }
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use sc_extract_generated::ELightType;

use crate::object_container::XmlNode;

/// Every lamp and probe of one container, in its frame. Neither the lights
/// of nested containers nor those of placed items (a lamp prop) are in it,
/// and nor are the few of the oldest containers that describe a light with
/// `Properties` instead of a component.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ContainerLights {
    pub lamps: Vec<Lamp>,
    pub probes: Vec<Probe>,
}

/// An `EntityComponentLight`.
#[derive(Debug, Clone, PartialEq)]
pub struct Lamp {
    pub name: String,
    pub position: [f64; 3],
    /// Quaternion `(w, x, y, z)`. A projector shines along its +x.
    pub rotation: [f32; 4],
    /// `lightType`.
    pub kind: ELightType,
    pub active: bool,
    /// `useTemperature`: the states' `temperature` counts, not their `color`.
    pub use_temperature: bool,
    /// The light group's states; a place at rest shows `default`.
    pub default: LampState,
    pub auxiliary: LampState,
    pub emergency: LampState,
    /// `lightRadius`: how far it reaches, m.
    pub radius: f32,
    /// `bulbRadius`: the size of the source, m.
    pub bulb_radius: f32,
    /// `planeWidth`, `planeHeight`: the size of a planar source, m.
    pub plane: [f32; 2],
    /// `FOV`: a projector's full angle, degrees.
    pub fov: f32,
    /// The image a projector throws.
    pub texture: Option<String>,
}

/// One state of a [`Lamp`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LampState {
    pub intensity: f32,
    pub color: [f32; 3],
    /// Kelvin.
    pub temperature: f32,
}

/// An `EntityComponentEnvironmentLight`: a reflection probe.
#[derive(Debug, Clone, PartialEq)]
pub struct Probe {
    pub name: String,
    pub position: [f64; 3],
    /// Quaternion `(w, x, y, z)`: its box's axes, and its image's.
    pub rotation: [f32; 4],
    pub active: bool,
    /// The default state's.
    pub intensity: f32,
    pub color: [f32; 3],
    /// `cubemapTexture`; `None` for a probe captured while playing.
    pub texture: Option<String>,
    /// `sizeParams`: the box it lights, m.
    pub size: [f32; 3],
    /// `boxProject` and `boxSize`: the box its image is projected on, m.
    pub projection: Option<[f32; 3]>,
}

/// `(w, x, y, z)`.
const UNTURNED: [f32; 4] = [1.0, 0.0, 0.0, 0.0];

impl ContainerLights {
    /// Read them from a `.soc`'s tree
    /// ([`object_container::decode`](crate::object_container::decode)).
    pub fn read(root: &XmlNode) -> Self {
        let mut out = Self::default();
        for entity in root.find_all("Entity") {
            let position = numbers(entity.attr("Pos")).unwrap_or_default();
            let rotation = numbers(entity.attr("Rotate")).unwrap_or(UNTURNED);
            let Some(baked) = own(entity, "BakedInLights") else {
                if let Some(data) = child(entity, "PropertiesDataCore") {
                    out.add(entity, data, position, rotation);
                }
                continue;
            };
            for light in &baked.children {
                let form = light.children_named("RelativeXForm").next();
                let form = |key: &str| form.and_then(|f| f.attr(key));
                let offset = numbers(form("translation")).unwrap_or_default();
                let moved = rotate(rotation, offset);
                let own = numbers(form("rotation")).unwrap_or(UNTURNED);
                out.add(
                    light,
                    light,
                    std::array::from_fn(|i| position[i] + moved[i]),
                    multiply(rotation, own),
                );
            }
        }
        out
    }

    /// The light of `node`, whose component is in `data`.
    fn add(&mut self, node: &XmlNode, data: &XmlNode, position: [f64; 3], rotation: [f32; 4]) {
        let name = node.attr("Name").unwrap_or_default().to_string();
        if let Some(c) = child(data, "EntityComponentLight") {
            self.lamps.push(Lamp {
                name,
                position,
                rotation,
                kind: ELightType::from_dcb_str(c.attr("lightType").unwrap_or("Omni")),
                active: flag(c, "active", true),
                use_temperature: flag(c, "useTemperature", false),
                default: LampState::read(c, "defaultState"),
                auxiliary: LampState::read(c, "auxiliaryState"),
                emergency: LampState::read(c, "emergencyState"),
                radius: number(c, "sizeParams", "lightRadius", 10.0),
                bulb_radius: number(c, "sizeParams", "bulbRadius", 0.05),
                plane: ["planeWidth", "planeHeight"].map(|k| number(c, "sizeParams", k, 1.0)),
                fov: number(c, "projectorParams", "FOV", 90.0),
                texture: text(c, "projectorParams", "texture"),
            });
        } else if let Some(c) = child(data, "EntityComponentEnvironmentLight") {
            let state = LampState::read(c, "defaultState");
            let size = |group, keys: [&str; 3]| keys.map(|k| number(c, group, k, 10.0));
            self.probes.push(Probe {
                name,
                position,
                rotation,
                active: flag(c, "active", true),
                intensity: state.intensity,
                color: state.color,
                texture: text(c, "miscParams", "cubemapTexture"),
                size: size("sizeParams", ["sizeX", "sizeY", "sizeZ"]),
                projection: child(c, "projectionParams")
                    .is_some_and(|p| flag(p, "boxProject", false))
                    .then(|| size("projectionParams", ["boxSizeX", "boxSizeY", "boxSizeZ"])),
            });
        }
    }
}

impl LampState {
    fn read(component: &XmlNode, state: &str) -> Self {
        let color = child(component, state).and_then(|s| child(s, "color"));
        Self {
            intensity: number(component, state, "intensity", 1.0),
            color: ["r", "g", "b"].map(|k| parse(color.and_then(|c| c.attr(k)), 1.0)),
            temperature: number(component, state, "temperature", 6600.0),
        }
    }
}

/// The first `tag` below `node` that is not an entity nested in it.
fn own<'a>(node: &'a XmlNode, tag: &str) -> Option<&'a XmlNode> {
    let below = node.children.iter().filter(|c| c.tag != "Entity");
    below
        .into_iter()
        .find_map(|c| if c.tag == tag { Some(c) } else { own(c, tag) })
}

fn child<'a>(node: &'a XmlNode, tag: &str) -> Option<&'a XmlNode> {
    node.children.iter().find(|c| c.tag == tag)
}

fn parse(value: Option<&str>, default: f32) -> f32 {
    value.and_then(|v| v.trim().parse().ok()).unwrap_or(default)
}

fn number(component: &XmlNode, group: &str, key: &str, default: f32) -> f32 {
    parse(child(component, group).and_then(|g| g.attr(key)), default)
}

fn text(component: &XmlNode, group: &str, key: &str) -> Option<String> {
    child(component, group)
        .and_then(|g| g.attr(key))
        .filter(|t| !t.is_empty())
        .map(str::to_string)
}

fn flag(node: &XmlNode, key: &str, default: bool) -> bool {
    node.attr(key).map_or(default, |v| v == "1")
}

/// Exactly `N` comma-separated numbers.
fn numbers<T: std::str::FromStr, const N: usize>(value: Option<&str>) -> Option<[T; N]> {
    let list: Vec<T> = value?
        .split(',')
        .map_while(|p| p.trim().parse().ok())
        .collect();
    list.try_into().ok()
}

/// The turn `b`, then `a`.
fn multiply([aw, ax, ay, az]: [f32; 4], [bw, bx, by, bz]: [f32; 4]) -> [f32; 4] {
    [
        aw * bw - ax * bx - ay * by - az * bz,
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
    ]
}

/// `v` turned by the quaternion `(w, x, y, z)`.
fn rotate(q: [f32; 4], v: [f64; 3]) -> [f64; 3] {
    let [w, x, y, z] = q.map(f64::from);
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let t = cross([x, y, z], v).map(|c| 2.0 * c);
    let u = cross([x, y, z], t);
    std::array::from_fn(|i| v[i] + w * t[i] + u[i])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object_container::decode;

    #[test]
    fn reads_single_and_baked_lights() {
        let xml = r#"<Entities>
          <Entity Name="spot" EntityClass="Light" Pos="1,2,3"><PropertiesDataCore>
            <EntityComponentLight lightType="Projector" active="0" useTemperature="1">
              <defaultState intensity="2.5" temperature="3500"><color r="1" g="0.5" b="0"/></defaultState>
              <sizeParams lightRadius="20" bulbRadius="0.1"/>
              <projectorParams FOV="60" texture=""/>
            </EntityComponentLight></PropertiesDataCore></Entity>
          <Entity Name="group" EntityClass="LightGroup" Pos="10,0,0" Rotate="0.70710677,0,0,0.70710677">
            <BakedInLights>
              <Light Name="bulb"><RelativeXForm translation="1,0,0" rotation="1,0,0,0"/>
                <EntityComponentLight lightType="Omni"/></Light>
              <Light Name="env"><RelativeXForm translation="0,0,2"/>
                <EntityComponentEnvironmentLight>
                  <miscParams cubemapTexture="room_cm.tif"/>
                  <sizeParams sizeX="4" sizeY="5" sizeZ="6"/>
                </EntityComponentEnvironmentLight></Light>
            </BakedInLights></Entity>
          <Entity Name="door" EntityClass="Door">
            <Entity Name="lamp" EntityClass="Light">
              <EntityComponentLight FireAreaGUID="a link, not the lamp"/>
              <PropertiesDataCore><EntityComponentLight/></PropertiesDataCore></Entity></Entity>
        </Entities>"#;
        let lights = ContainerLights::read(&decode(xml.as_bytes()).unwrap().unwrap());
        let [spot, bulb, nested] = &lights.lamps[..] else {
            panic!("{lights:?}")
        };
        assert_eq!(
            (spot.name.as_str(), spot.position),
            ("spot", [1.0, 2.0, 3.0])
        );
        assert_eq!((&spot.kind, spot.active), (&ELightType::Projector, false));
        assert_eq!((spot.radius, spot.fov), (20.0, 60.0));
        assert_eq!(spot.texture, None);
        assert_eq!(spot.default.color, [1.0, 0.5, 0.0]);
        // The group is turned 90 degrees about z.
        assert!((bulb.position[0] - 10.0).abs() < 1e-6 && (bulb.position[1] - 1.0).abs() < 1e-6);
        assert!((bulb.rotation[3] - 0.707_106_77).abs() < 1e-6);
        assert_eq!(bulb.default.intensity, 1.0, "left out: the default");
        assert_eq!((nested.name.as_str(), nested.radius), ("lamp", 10.0));
        let [probe] = &lights.probes[..] else {
            panic!("{lights:?}")
        };
        assert_eq!(probe.position, [10.0, 0.0, 2.0]);
        assert_eq!(probe.texture.as_deref(), Some("room_cm.tif"));
        assert_eq!((probe.size, probe.projection), ([4.0, 5.0, 6.0], None));
    }

    #[test]
    fn a_projector_shines_along_its_x_axis() {
        // The self-land hangar's key light on the +x side leans down and to -x.
        let way = rotate([0.0, -0.461_748_84, 0.0, 0.887_010_7], [1.0, 0.0, 0.0]);
        assert!((way[0] + 0.574).abs() < 1e-3 && (way[2] + 0.819).abs() < 1e-3);
    }
}
