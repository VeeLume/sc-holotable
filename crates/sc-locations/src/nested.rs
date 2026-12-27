//! Following object containers into the ones they nest
//! ([`NestedContainers`]).

use std::collections::{HashMap, HashSet};

use sc_extract::object_container::{Socpak, XmlNode, decode};
use sc_extract::{AssetSource, Guid, Result};
use tracing::warn;

use crate::interior::{InteriorContainer, InteriorRoot, Transform, compose, guid, parse_transform};
use crate::object_containers::{normalize_socpak_path, parallel_map};

/// The list of nested containers in the main `.xml` of a socpak.
const CHILDREN: &str = "ChildObjectContainers";

/// Every container that some socpaks nest, placed in the frame of the roots,
/// with what a reader takes from each file.
///
/// [`LocationInterior`](crate::LocationInterior) is this with everything a
/// place is made of. For one thing out of many files, [`read`](Self::read)
/// it alone:
///
/// ```no_run
/// use sc_extract::AssetSource;
/// use sc_locations::{InteriorRoot, NestedContainers};
///
/// let install = sc_discovery::discover_primary()?;
/// let assets = AssetSource::from_install(&install)?;
/// let root = InteriorRoot::new("objectcontainers/pu/system/pyro/pyro2.socpak");
/// let members = NestedContainers::read(&assets, &[root], f64::INFINITY, |pak, _| Ok(pak.len()))?;
/// for container in &members.containers {
///     let files = members.contents_of(container);
///     println!("{}: {files:?} files at {:?}", container.name, container.transform);
/// }
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone)]
pub struct NestedContainers<T> {
    /// The roots and all they nest, parents before their children. The same
    /// socpak can stand in it many times, once per place.
    pub containers: Vec<InteriorContainer>,
    /// By [`InteriorContainer::socpak`]; each file is read once.
    pub contents: HashMap<String, T>,
    /// Files that could not be read (path, reason).
    pub unread: Vec<(String, String)>,
}

/// What one socpak gives: the containers it nests, parents before their
/// children, what was wanted of it, and its members that could not be read.
pub(crate) type Found<T> = (Vec<Child>, T, Vec<(String, String)>);

pub(crate) struct Child {
    pub(crate) socpak: Option<String>,
    pub(crate) name: String,
    pub(crate) entity: Option<Guid>,
    pub(crate) slots: Option<Guid>,
    /// Index into the same list.
    pub(crate) parent: Option<usize>,
    pub(crate) transform: Transform,
}

impl<T: Send> NestedContainers<T> {
    /// Read `roots` and every socpak they nest. `read` gets each file once
    /// with its main `.xml`, which lists what kinds of thing are in it
    /// (`ComponentMetadata`). A container further than `reach` metres from
    /// the origin is left out with all it nests.
    ///
    /// Fails when a root cannot be read; a nested one goes to
    /// [`unread`](Self::unread).
    pub fn read(
        assets: &AssetSource,
        roots: &[InteriorRoot],
        reach: f64,
        read: impl Fn(&mut Socpak, &XmlNode) -> Result<T> + Sync,
    ) -> Result<Self>
    where
        T: Default,
    {
        Self::descend(roots, reach, |socpak| {
            let mut pak = Socpak::open(assets.read_data(socpak)?)?;
            let main = main_member(socpak);
            let is_main = |name: &String| name.replace('\\', "/").eq_ignore_ascii_case(&main);
            let at = (0..pak.len()).find(|&i| pak.name(i).as_ref().is_some_and(is_main));
            let tree = at.map(|i| pak.read(i)).transpose()?;
            let Some(tree) = tree.map(|bytes| decode(&bytes)).transpose()?.flatten() else {
                return Ok((Vec::new(), T::default(), Vec::new()));
            };
            Ok((children(&tree), read(&mut pak, &tree)?, Vec::new()))
        })
    }

    pub(crate) fn descend(
        roots: &[InteriorRoot],
        reach: f64,
        read: impl Fn(&str) -> Result<Found<T>> + Sync,
    ) -> Result<Self> {
        let mut out = Self {
            containers: Vec::new(),
            contents: HashMap::new(),
            unread: Vec::new(),
        };
        let mut lists: HashMap<String, Vec<Child>> = HashMap::new();
        // Per container the one whose socpak lists it: not its parent, which
        // can be another one of the same list.
        let mut listed_in: Vec<Option<usize>> = Vec::new();
        for root in roots {
            listed_in.push(None);
            out.containers.push(InteriorContainer {
                socpak: Some(normalize_socpak_path(&root.socpak)),
                name: root.name.clone(),
                entity: None,
                slots: root.slots,
                parent: None,
                transform: root.transform,
            });
        }
        let mut level: Vec<usize> = (0..roots.len()).collect();
        let mut at_roots = true;
        while !level.is_empty() {
            let mut seen = HashSet::new();
            let new: Vec<String> = (level.iter())
                .filter_map(|&c| out.containers[c].socpak.clone())
                .filter(|s| !lists.contains_key(s) && seen.insert(s.clone()))
                .collect();
            let found = parallel_map(&new, |socpak| read(socpak));
            for (socpak, found) in new.into_iter().zip(found) {
                match found {
                    Ok((children, contents, unread)) => {
                        out.unread.extend(unread);
                        out.contents.insert(socpak.clone(), contents);
                        lists.insert(socpak, children);
                    }
                    Err(error) if at_roots => return Err(error),
                    Err(error) => {
                        warn!(socpak, %error, "object container unreadable");
                        out.unread.push((socpak.clone(), error.to_string()));
                        lists.insert(socpak, Vec::new());
                    }
                }
            }
            at_roots = false;
            let mut next = Vec::new();
            for container in level {
                let socpak = out.containers[container].socpak.as_ref();
                if let Some(children) = socpak.and_then(|s| lists.get(s)) {
                    out.nest(container, children, reach, &mut listed_in, &mut next);
                }
            }
            level = next;
        }
        Ok(out)
    }

    /// What was read from a container's file.
    pub fn contents_of(&self, container: &InteriorContainer) -> Option<&T> {
        self.contents.get(container.socpak.as_ref()?)
    }

    /// Add the containers nested in `container` that are within `reach`;
    /// `next` gets those with a socpak to read, and `listed_in` grows with
    /// `containers`.
    fn nest(
        &mut self,
        container: usize,
        children: &[Child],
        reach: f64,
        listed_in: &mut Vec<Option<usize>>,
        next: &mut Vec<usize>,
    ) {
        // Per child its container, `None` for one left out.
        let mut placed: Vec<Option<usize>> = Vec::with_capacity(children.len());
        for child in children {
            let parent = match child.parent {
                Some(p) => placed[p],
                None => Some(container),
            };
            let Some(parent) = parent else {
                placed.push(None);
                continue;
            };
            let transform = compose(&self.containers[parent].transform, &child.transform);
            let far = transform.iter().map(|r| r[3] * r[3]).sum::<f64>().sqrt() > reach;
            if far || self.holds(listed_in, container, child.socpak.as_deref()) {
                placed.push(None);
                continue;
            }
            let index = self.containers.len();
            placed.push(Some(index));
            if child.socpak.is_some() {
                next.push(index);
            }
            listed_in.push(Some(container));
            self.containers.push(InteriorContainer {
                socpak: child.socpak.clone(),
                name: child.name.clone(),
                entity: child.entity,
                slots: child.slots,
                parent: Some(parent),
                transform,
            });
        }
    }

    /// Whether `socpak` is that of `container` or of one it was read
    /// through: a file that lists itself would never end. One that stands
    /// inside another of its own kind in the same list is fine (two halves
    /// of a corridor do).
    fn holds(&self, listed_in: &[Option<usize>], container: usize, socpak: Option<&str>) -> bool {
        let up = |&c: &usize| listed_in[c];
        let mut chain = std::iter::successors(Some(container), up);
        let holds =
            socpak.is_some() && chain.any(|c| self.containers[c].socpak.as_deref() == socpak);
        if holds {
            warn!(?socpak, "an object container nests itself");
        }
        holds
    }
}

/// The name of a socpak's main `.xml`.
pub(crate) fn main_member(socpak: &str) -> String {
    let file = socpak.rsplit('/').next().unwrap_or(socpak);
    format!("{}.xml", file.trim_end_matches(".socpak"))
}

/// The containers a main `.xml` nests, parents before their children.
pub(crate) fn children(tree: &XmlNode) -> Vec<Child> {
    let mut out = Vec::new();
    if let Some(found) = tree.find_all(CHILDREN).next() {
        list(&mut out, found, None);
    }
    out
}

/// Add a `<ChildObjectContainers>` list, parents before their children.
fn list(out: &mut Vec<Child>, list: &XmlNode, parent: Option<usize>) {
    for c in list.children_named("Child") {
        let file = c.attr("name").unwrap_or_default();
        // A child of the socpak itself (`external="0"`) is a layer of
        // its own content, not a container.
        if !file.is_empty() && !file.to_ascii_lowercase().ends_with(".socpak") {
            continue;
        }
        let index = out.len();
        out.push(Child {
            socpak: (!file.is_empty()).then(|| normalize_socpak_path(file)),
            name: c.attr("entityName").unwrap_or_default().to_string(),
            entity: guid(c.attr("guid")),
            slots: None,
            parent,
            transform: parse_transform(c.attr("pos"), c.attr("rot"), None),
        });
        for nested in c.children_named(CHILDREN) {
            self::list(out, nested, Some(index));
        }
    }
}
