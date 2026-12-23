//! The names an item has besides its own: those of its re-exports, and of
//! the re-exports of what it is in.

use std::collections::{BTreeMap, BTreeSet};

use lsdocs_apidoc::Item;
use serde::{Deserialize, Serialize};

use crate::showing::ByItem;
use crate::{Family, Language, language_of};

/// How many names of one item are known: modules that re-export each other
/// give it any number.
const MAX: usize = 64;

/// The re-exports that are names of an extracted item.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Names {
    /// The path of the item each re-export stands for.
    items: ByItem<Vec<String>>,
    /// The re-exports of each item.
    names: ByItem<Vec<Vec<String>>>,
}

impl Names {
    /// The names `items` have, in the domains whose re-exports are names.
    pub fn read<F: Family>(family: &F, items: &[Item]) -> Self {
        let mut out = Self::default();
        for language in family.languages() {
            if !language.reexports_are_names() {
                continue;
            }
            let domain = language.domain();
            let mut paths: BTreeSet<&[String]> = BTreeSet::new();
            let mut reexports: BTreeMap<&[String], &[String]> = BTreeMap::new();
            for item in items
                .iter()
                .filter(|top| {
                    language_of(family, top.domain.as_deref().unwrap_or_default())
                        .map(Language::domain)
                        == Some(domain)
                })
                .flat_map(Item::walk)
            {
                match &item.reexport_of {
                    Some(of) => {
                        reexports.entry(&item.path).or_insert(of);
                    }
                    None => {
                        paths.insert(&item.path);
                    }
                }
            }
            reexports.retain(|path, _| !paths.contains(path));
            for (path, of) in &reexports {
                let Some(item) = follow(&paths, &reexports, of.to_vec()) else {
                    continue;
                };
                if path.starts_with(&item) {
                    continue;
                }
                out.names
                    .0
                    .entry((domain.to_owned(), item.clone()))
                    .or_default()
                    .push(path.to_vec());
                out.items.0.insert((domain.to_owned(), path.to_vec()), item);
            }
        }
        out
    }

    /// The path of the item the re-export at `path` stands for.
    pub fn stands_for(&self, domain: &str, path: &[String]) -> Option<&[String]> {
        self.items
            .0
            .get(&(domain.to_owned(), path.to_vec()))
            .map(Vec::as_slice)
    }

    /// The item's own path for `path`, a name it has by the re-export of
    /// something it is in.
    pub fn own(&self, domain: &str, path: &[String]) -> Option<Vec<String>> {
        let mut path = path.to_vec();
        let mut found = false;
        for _ in 0..MAX {
            let Some((depth, of)) = (1..=path.len())
                .rev()
                .find_map(|depth| Some((depth, self.stands_for(domain, &path[..depth])?)))
            else {
                break;
            };
            let mut next = of.to_vec();
            next.extend_from_slice(&path[depth..]);
            path = next;
            found = true;
        }
        found.then_some(path)
    }

    /// The other names of the item at `path`.
    pub fn of(&self, domain: &str, path: &[String]) -> Vec<Vec<String>> {
        let mut out = Vec::new();
        if !self.names.0.is_empty() {
            self.collect(domain, path, &mut Vec::new(), &mut out);
        }
        out
    }

    /// Adds the names `path` has by the re-exports not in `used`, which led
    /// to it.
    fn collect(
        &self,
        domain: &str,
        path: &[String],
        used: &mut Vec<Vec<String>>,
        out: &mut Vec<Vec<String>>,
    ) {
        for depth in (1..=path.len()).rev() {
            let key = (domain.to_owned(), path[..depth].to_vec());
            for name in self.names.0.get(&key).into_iter().flatten() {
                if used.contains(name) || out.len() >= MAX {
                    continue;
                }
                let mut full = name.clone();
                full.extend_from_slice(&path[depth..]);
                if out.contains(&full) {
                    continue;
                }
                out.push(full.clone());
                used.push(name.clone());
                self.collect(domain, &full, used, out);
                used.pop();
            }
        }
    }
}

/// The one of `paths` that `path` leads to through `reexports`.
fn follow(
    paths: &BTreeSet<&[String]>,
    reexports: &BTreeMap<&[String], &[String]>,
    mut path: Vec<String>,
) -> Option<Vec<String>> {
    // Each step uses one; more of them go in circles.
    for _ in 0..=reexports.len().min(MAX) {
        if paths.contains(path.as_slice()) {
            return Some(path);
        }
        let (depth, of) = (1..=path.len())
            .rev()
            .find_map(|depth| Some((depth, reexports.get(&path[..depth])?)))?;
        let mut next = of.to_vec();
        next.extend_from_slice(&path[depth..]);
        path = next;
    }
    None
}
