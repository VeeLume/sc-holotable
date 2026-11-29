//! Which animation clip an item plays: `.chrparams` and Mannequin `.adb`.
//!
//! A geometry's `.chrparams` (same path, other extension) names its clips:
//! `<Animation name="Retract" path="…_retract.caf"/>`, relative paths under
//! the folder its `#filepath` entry gives. A Mannequin animation database
//! (`.adb`, named by an entity's `SAnimationControllerParams.AnimationDatabase`
//! relative to [`AnimationDatabase::ROOT`]) lists fragments: per fragment id
//! (`SeatState`), options keyed by fragment tags (`Retract`) and tags, each a
//! stack of layers playing clips by `.chrparams` name, optionally backwards
//! (`speed="-1"`). Both files are CryXmlB or plain XML.
//!
//! When the game plays which fragment is its own logic and is not in these
//! files. Clip names match case-insensitively: the `.adb` and `.chrparams` of
//! one item disagree on case (`retract` / `Retract`).
//!
//! ```no_run
//! use sc_extract::{AnimationDatabase, AssetSource, ChrParams};
//!
//! let install = sc_discovery::discover_primary()?;
//! let assets = AssetSource::from_install(&install)?;
//! let adb = AnimationDatabase::read(
//!     &assets,
//!     &AnimationDatabase::record_path(r"SCItems\Ships\SCItemSeat\GAMA_Syulen_Seat\GAMA_Syulen_SCItem_Seat_Anims.adb"),
//! )?;
//! let retract = adb.fragment("SeatState", "Retract").ok_or("no Retract")?;
//! let params = ChrParams::read(
//!     &assets,
//!     &ChrParams::path_for("Objects/Spaceships/Seats/GAMA/kit/gama_kit_seat_02_a.cga"),
//! )?;
//! for a in retract.layers.iter().flatten() {
//!     println!("{} -> {:?} at speed {}", a.name, params.clip(&a.name), a.speed);
//! }
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use crate::object_container::{self, XmlNode};
use crate::{AssetSource, Error, Result};

/// A geometry's clip list.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ChrParams {
    pub clips: Vec<ChrClip>,
}

/// One `<Animation>` entry naming a clip file.
#[derive(Debug, Clone, PartialEq)]
pub struct ChrClip {
    /// The name fragments play it by.
    pub name: String,
    /// The clip's archive path, joined with `#filepath` when relative.
    pub path: String,
}

impl ChrParams {
    /// The `.chrparams` path of a geometry file (`.cga`, `.chr`, …).
    pub fn path_for(geometry: &str) -> String {
        let stem = geometry
            .rsplit_once('.')
            .filter(|(_, ext)| !ext.contains(['/', '\\']))
            .map_or(geometry, |(stem, _)| stem);
        format!("{stem}.chrparams")
    }

    /// Read and parse `path` (with or without a `Data/` prefix).
    pub fn read(assets: &AssetSource, path: &str) -> Result<Self> {
        Self::parse(&crate::mesh::read_data(assets, path)?)
    }

    /// Parse `.chrparams` bytes. Entries whose name starts with `$` (the
    /// event database, …) are not clips and are left out.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let root = object_container::decode(bytes)?.ok_or_else(|| bad("no XML document"))?;
        let entries: Vec<&XmlNode> = root
            .find_all("AnimationList")
            .flat_map(|l| l.children_named("Animation"))
            .collect();
        let folder = entries
            .iter()
            .find(|e| e.attr("name") == Some("#filepath"))
            .and_then(|e| e.attr("path"))
            .unwrap_or_default()
            .trim_end_matches(['/', '\\']);
        let clips = entries
            .iter()
            .filter_map(|e| Some((e.attr("name")?, e.attr("path")?)))
            .filter(|(name, _)| !name.starts_with(['$', '#']))
            .map(|(name, path)| ChrClip {
                name: name.to_string(),
                path: if path.contains(['/', '\\']) || folder.is_empty() {
                    path.to_string()
                } else {
                    format!("{folder}/{path}")
                },
            })
            .collect();
        Ok(Self { clips })
    }

    /// The clip file `name` plays (case-insensitive).
    pub fn clip(&self, name: &str) -> Option<&str> {
        self.clips
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(name))
            .map(|c| c.path.as_str())
    }
}

/// A Mannequin animation database.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AnimationDatabase {
    /// In file order.
    pub fragments: Vec<Fragment>,
}

/// One fragment option.
#[derive(Debug, Clone, PartialEq)]
pub struct Fragment {
    /// The fragment id it belongs to (`SeatState`).
    pub id: String,
    /// `Tags`, split on `+`; empty for the default option.
    pub tags: Vec<String>,
    /// `FragTags`, split on `+` (`Retract`).
    pub frag_tags: Vec<String>,
    /// `AnimLayer`s, each its clips in order.
    pub layers: Vec<Vec<FragmentClip>>,
}

/// A clip a fragment layer plays.
#[derive(Debug, Clone, PartialEq)]
pub struct FragmentClip {
    /// The `.chrparams` name ([`ChrParams::clip`]).
    pub name: String,
    /// Playback rate; negative plays the clip backwards, from its end.
    pub speed: f32,
}

impl AnimationDatabase {
    /// The folder `SAnimationControllerParams.AnimationDatabase` paths are
    /// relative to.
    pub const ROOT: &'static str = "Animations/Mannequin/ADB";

    /// The archive path of a record's `AnimationDatabase` value.
    pub fn record_path(value: &str) -> String {
        format!(
            "{}/{}",
            Self::ROOT,
            value.replace('\\', "/").trim_start_matches('/')
        )
    }

    /// Read and parse `path` (with or without a `Data/` prefix).
    pub fn read(assets: &AssetSource, path: &str) -> Result<Self> {
        Self::parse(&crate::mesh::read_data(assets, path)?)
    }

    /// Parse `.adb` bytes.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let root = object_container::decode(bytes)?.ok_or_else(|| bad("no XML document"))?;
        let list = root
            .find_all("FragmentList")
            .next()
            .ok_or_else(|| bad("no <FragmentList>"))?;
        let split = |s: Option<&str>| -> Vec<String> {
            s.unwrap_or_default()
                .split('+')
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(str::to_string)
                .collect()
        };
        let mut fragments = Vec::new();
        for id in &list.children {
            for f in id.children_named("Fragment") {
                fragments.push(Fragment {
                    id: id.tag.clone(),
                    tags: split(f.attr("Tags")),
                    frag_tags: split(f.attr("FragTags")),
                    layers: f
                        .children_named("AnimLayer")
                        .map(|l| {
                            l.children_named("Animation")
                                .filter_map(|a| {
                                    Some(FragmentClip {
                                        name: a.attr("name")?.to_string(),
                                        speed: a
                                            .attr("speed")
                                            .and_then(|s| s.parse().ok())
                                            .unwrap_or(1.0),
                                    })
                                })
                                .collect()
                        })
                        .collect(),
                });
            }
        }
        Ok(Self { fragments })
    }

    /// The default option (no `Tags`) of fragment `id` carrying `frag_tag`,
    /// else its first tagged option.
    pub fn fragment(&self, id: &str, frag_tag: &str) -> Option<&Fragment> {
        let mut options = self.fragments.iter().filter(|f| {
            f.id.eq_ignore_ascii_case(id)
                && f.frag_tags.iter().any(|t| t.eq_ignore_ascii_case(frag_tag))
        });
        let first = options.next()?;
        if first.tags.is_empty() {
            return Some(first);
        }
        options.find(|f| f.tags.is_empty()).or(Some(first))
    }
}

fn bad(what: &str) -> Error {
    Error::Mannequin(what.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chrparams_joins_relative_paths_with_filepath() {
        let p = ChrParams::parse(
            br##"<Params><AnimationList>
                <Animation name="$AnimEventDatabase" path="a/events/x.animevents"/>
                <Animation name="#filepath" path="Animations/Seats/kit"/>
                <Animation name="deploy" path="x_deploy.caf"/>
                <Animation name="Retract" path="x_Retract.caf"/>
                <Animation name="other" path="Elsewhere/y.caf"/>
            </AnimationList></Params>"##,
        )
        .unwrap();
        assert_eq!(p.clips.len(), 3);
        assert_eq!(
            p.clip("retract"),
            Some("Animations/Seats/kit/x_Retract.caf")
        );
        assert_eq!(p.clip("other"), Some("Elsewhere/y.caf"));
        assert_eq!(
            ChrParams::path_for("Objects/Seats/kit/x.cga"),
            "Objects/Seats/kit/x.chrparams"
        );
    }

    #[test]
    fn adb_reads_fragments_and_backwards_clips() {
        let db = AnimationDatabase::parse(
            br##"<AnimDB FragDef="f.xml" TagDef="t.xml"><FragmentList><SeatState>
                <Fragment Tags="Special" FragTags="Retract"><AnimLayer><Animation name="special"/></AnimLayer></Fragment>
                <Fragment Tags="" FragTags="Deploy"><AnimLayer><Animation name="retract" speed="-1"/></AnimLayer></Fragment>
                <Fragment Tags="" FragTags="Retract"><AnimLayer><Animation name="retract"/></AnimLayer></Fragment>
            </SeatState></FragmentList></AnimDB>"##,
        )
        .unwrap();
        let deploy = db.fragment("SeatState", "Deploy").unwrap();
        assert_eq!(deploy.layers[0][0].speed, -1.0);
        let retract = db.fragment("SeatState", "Retract").unwrap();
        assert!(retract.tags.is_empty());
        assert_eq!(retract.layers[0][0].name, "retract");
        assert_eq!(
            AnimationDatabase::record_path(r"SCItems\Ships\a.adb"),
            "Animations/Mannequin/ADB/SCItems/Ships/a.adb"
        );
    }
}
