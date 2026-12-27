//! Which animation clip an item plays: `.chrparams` and Mannequin `.adb`.
//!
//! A geometry's `.chrparams` (same path, other extension) names its clips:
//! `<Animation name="Retract" path="…_retract.caf"/>`, relative paths under
//! the folder its `#filepath` entry gives. Many of those files are only in the
//! `.dba` pack its `$TracksDatabase` entry names: [`ChrParams::read_clip`]. A Mannequin animation database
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

use std::collections::HashMap;

use crate::object_container::{self, XmlNode};
use crate::{AnimationClip, AnimationClips, AssetSource, Error, Result};

/// A geometry's clip list.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ChrParams {
    pub clips: Vec<ChrClip>,
    /// Folders whose every `.caf` is a clip named by its file stem: the
    /// `name="*"` entries (a character skeleton's `path="*/*.caf"` under its
    /// `#filepath`). Resolve them with [`ChrParams::wildcard_clips`].
    pub wildcards: Vec<String>,
    /// `$TracksDatabase`: the `.dba` packs that hold clips the archive does
    /// not have as a `.caf`. [`ChrParams::read_clip`] looks in them.
    pub databases: Vec<String>,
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
        let wildcards = entries
            .iter()
            .filter(|e| e.attr("name") == Some("*"))
            .map(|_| folder.to_string())
            .filter(|f| !f.is_empty())
            .collect();
        let clips = entries
            .iter()
            .filter_map(|e| Some((e.attr("name")?, e.attr("path")?)))
            .filter(|(name, _)| !name.starts_with(['$', '#', '*']))
            .map(|(name, path)| ChrClip {
                name: name.to_string(),
                path: if path.contains(['/', '\\']) || folder.is_empty() {
                    path.to_string()
                } else {
                    format!("{folder}/{path}")
                },
            })
            .collect();
        let databases = entries
            .iter()
            .filter(|e| e.attr("name") == Some("$TracksDatabase"))
            .filter_map(|e| Some(e.attr("path")?.to_string()))
            .collect();
        Ok(Self {
            clips,
            wildcards,
            databases,
        })
    }

    /// The clip file `name` plays (case-insensitive), among the named
    /// entries; wildcard clips come from [`ChrParams::wildcard_clips`].
    pub fn clip(&self, name: &str) -> Option<&str> {
        self.clips
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(name))
            .map(|c| c.path.as_str())
    }

    /// The clip `name` plays (case-insensitive), wherever it is: the `.caf`
    /// of its entry, else the same clip in one of
    /// [`ChrParams::databases`], else a `.caf` in a wildcard folder. `None`
    /// when the list has no such clip or no file holds it.
    ///
    /// A name that only a wildcard covers and no pack holds costs a scan of
    /// the archive listing.
    pub fn read_clip(&self, assets: &AssetSource, name: &str) -> Result<Option<AnimationClip>> {
        let found = |read: Result<AnimationClips>| match read {
            Ok(c) => Ok(Some(c)),
            Err(Error::FileNotInP4k(_)) => Ok(None),
            Err(error) => Err(error),
        };
        let plain = |path: &str| {
            let path = path.to_ascii_lowercase().replace('\\', "/");
            path.strip_prefix("data/")
                .map(str::to_string)
                .unwrap_or(path)
        };
        let listed = self.clip(name);
        if let Some(path) = listed
            && let Some(file) = found(AnimationClips::read(assets, path))?
        {
            return Ok(file.clips.into_iter().next());
        }
        let folders: Vec<String> = (self.wildcards.iter())
            .map(|f| format!("{}/", plain(f)))
            .collect();
        let file = format!("/{}.caf", name.to_ascii_lowercase());
        let is_it = |clip: &AnimationClip| {
            let at = plain(&clip.name);
            match listed {
                Some(path) => at == plain(path),
                None => at.ends_with(&file) && folders.iter().any(|f| at.starts_with(f.as_str())),
            }
        };
        for pack in &self.databases {
            let pack = found(AnimationClips::read(assets, pack))?;
            if let Some(clip) = pack.and_then(|p| p.clips.into_iter().find(&is_it)) {
                return Ok(Some(clip));
            }
        }
        if listed.is_some() {
            return Ok(None);
        }
        match self.wildcard_clips(assets).get(&name.to_ascii_lowercase()) {
            Some(path) => Ok(AnimationClips::read(assets, path)?.clips.into_iter().next()),
            None => Ok(None),
        }
    }

    /// Every loose `.caf` under the [`ChrParams::wildcards`] folders, keyed
    /// by lower-case file stem (the name a fragment plays it by), at any
    /// depth: the female skeleton's seat idles sit three folders down
    /// (`spaceships/cockpit_types/cockpit_dualstick/`). One scan of the
    /// archive listing; keep the map. A stem found twice keeps its first
    /// path, in archive order.
    pub fn wildcard_clips(&self, assets: &AssetSource) -> HashMap<String, String> {
        let folders: Vec<String> = self
            .wildcards
            .iter()
            .map(|f| format!("{}/", f.to_ascii_lowercase().replace('\\', "/")))
            .collect();
        let mut out = HashMap::new();
        if folders.is_empty() {
            return out;
        }
        for entry in assets.find(|p| p.len() > 4 && p[p.len() - 4..].eq_ignore_ascii_case(".caf")) {
            let path = entry.name.replace('\\', "/");
            let lower = path.to_ascii_lowercase();
            let lower = lower.strip_prefix("data/").unwrap_or(&lower);
            if !folders.iter().any(|f| lower.starts_with(f.as_str())) {
                continue;
            }
            let stem = lower
                .rsplit('/')
                .next()
                .and_then(|f| f.strip_suffix(".caf"))
                .unwrap_or_default();
            out.entry(stem.to_string()).or_insert(path);
        }
        out
    }
}

/// A Mannequin animation database.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AnimationDatabase {
    /// In file order.
    pub fragments: Vec<Fragment>,
    /// The databases it routes fragments to (`<SubADB>`), in file order.
    pub sub_databases: Vec<SubDatabase>,
}

/// One `<SubADB>`: fragments routed to another database file.
#[derive(Debug, Clone, PartialEq)]
pub struct SubDatabase {
    /// `Tags`, split on `+`; empty for an untagged route.
    pub tags: Vec<String>,
    /// The database file (`Animations/Mannequin/ADB/…`).
    pub file: String,
    /// The fragment ids routed (`<FragmentID Name=…>`); empty routes all.
    pub fragment_ids: Vec<String>,
}

impl SubDatabase {
    /// Whether this route takes fragment `id`.
    pub fn routes(&self, id: &str) -> bool {
        self.fragment_ids.is_empty() || self.fragment_ids.iter().any(|f| f.eq_ignore_ascii_case(id))
    }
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
        let list = root.find_all("FragmentList").next();
        if list.is_none() && root.find_all("SubADB").next().is_none() {
            return Err(bad("no <FragmentList> or <SubADB>"));
        }
        let split = |s: Option<&str>| -> Vec<String> {
            s.unwrap_or_default()
                .split('+')
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(str::to_string)
                .collect()
        };
        let mut fragments = Vec::new();
        for id in list.iter().flat_map(|l| &l.children) {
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
        let sub_databases = root
            .find_all("SubADB")
            .filter_map(|sub| {
                Some(SubDatabase {
                    tags: split(sub.attr("Tags")),
                    file: sub.attr("File")?.to_string(),
                    fragment_ids: sub
                        .children_named("FragmentID")
                        .filter_map(|f| f.attr("Name").map(str::to_string))
                        .collect(),
                })
            })
            .collect();
        Ok(Self {
            fragments,
            sub_databases,
        })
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
                <Animation name="$TracksDatabase" path="Animations/Seats/kit.dba"/>
                <Animation name="#filepath" path="Animations/Seats/kit"/>
                <Animation name="deploy" path="x_deploy.caf"/>
                <Animation name="Retract" path="x_Retract.caf"/>
                <Animation name="other" path="Elsewhere/y.caf"/>
            </AnimationList></Params>"##,
        )
        .unwrap();
        assert_eq!(p.clips.len(), 3);
        assert_eq!(p.databases, ["Animations/Seats/kit.dba"]);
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
    fn chrparams_keeps_wildcard_folders() {
        let p = ChrParams::parse(
            br##"<Params><AnimationList>
                <Animation name="#filepath" path="Animations/Characters/Human/female_v2"/>
                <Animation name="*" path="*/*.caf"/>
            </AnimationList></Params>"##,
        )
        .unwrap();
        assert!(p.clips.is_empty());
        assert_eq!(p.wildcards, ["Animations/Characters/Human/female_v2"]);
    }

    #[test]
    fn adb_reads_sub_database_routes() {
        let db = AnimationDatabase::parse(
            br##"<AnimDB><FragmentList/><SubADBs>
                <SubADB Tags="ESPR_Talon_Seat" File="Animations/Mannequin/ADB/Players/Seats/talon.adb">
                    <FragmentID Name="SeatState"/>
                </SubADB>
                <SubADB File="Animations/Mannequin/ADB/Players/Seats/all.adb"/>
            </SubADBs></AnimDB>"##,
        )
        .unwrap();
        assert_eq!(db.sub_databases.len(), 2);
        assert_eq!(db.sub_databases[0].tags, ["ESPR_Talon_Seat"]);
        assert!(db.sub_databases[0].routes("seatstate"));
        assert!(!db.sub_databases[0].routes("Locomotion"));
        assert!(db.sub_databases[1].routes("Locomotion"));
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
