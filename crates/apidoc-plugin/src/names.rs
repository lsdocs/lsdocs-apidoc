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

/// How many re-exports in a row give a name that is known: modules that lead
/// to each other in a circle have ever longer ones.
const STEPS: usize = 8;

/// Ends the path of a re-export set aside for the module it shares its
/// name with: `geo.solve`, the function, beside the module `geo.solve`. No
/// name of a language has it.
const ASIDE: char = '\0';

/// `path`, of a re-export beside a module of that name.
pub(crate) fn aside(path: &[String]) -> Vec<String> {
    let mut path = path.to_vec();
    if let Some(last) = path.last_mut() {
        last.push(ASIDE);
    }
    path
}

/// Whether `path` is that of a re-export beside another item: no link goes
/// there.
pub(crate) fn is_aside(path: &[String]) -> bool {
    path.iter().any(|part| part.ends_with(ASIDE))
}

/// `path` as it is written.
pub(crate) fn written(path: &[String]) -> Vec<String> {
    path.iter()
        .map(|part| part.trim_end_matches(ASIDE).to_owned())
        .collect()
}

/// `path` as what is shown with `parent` is called: what differs of it.
/// That is more than the last part for one named by its own form of the
/// parent (`Stack<Square>::push`).
pub(crate) fn name_in(path: &[String], parent: &[String], separator: &str) -> String {
    let around = parent.split_last().map_or(parent, |(_, around)| around);
    let rest = path
        .strip_prefix(parent)
        .or_else(|| path.strip_prefix(around))
        .filter(|rest| !rest.is_empty())
        .unwrap_or(path);
    written(rest).join(separator)
}

/// What `path` is called in a table of contents, in the item at `within`,
/// or, in none, in its own parent.
pub(crate) fn title(path: &[String], within: Option<&[String]>, separator: &str) -> String {
    let parent = path.split_last().map_or(path, |(_, parent)| parent);
    name_in(path, within.unwrap_or(parent), separator)
}

/// Sets the re-exports aside that share the path of another item, in the
/// domains whose re-exports are names.
pub(crate) fn set_aside<F: Family>(family: &F, items: &mut [Item]) {
    fn mark(item: &mut Item, paths: &BTreeSet<Vec<String>>) {
        if item.reexport_of.is_some() && paths.contains(&item.path) {
            item.path = aside(&item.path);
        }
        for member in &mut item.members {
            mark(member, paths);
        }
    }
    for language in family.languages() {
        if !language.reexports_are_names() {
            continue;
        }
        let of = |top: &Item| {
            language_of(family, top.domain.as_deref().unwrap_or_default()).map(Language::domain)
                == Some(language.domain())
        };
        let paths = items
            .iter()
            .filter(|top| of(top))
            .flat_map(Item::walk)
            .filter(|item| item.reexport_of.is_none())
            .map(|item| item.path.clone())
            .collect();
        for top in items.iter_mut().filter(|top| of(top)) {
            mark(top, &paths);
        }
    }
}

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

    /// Like [`own`](Self::own), by a re-export beside a module or another
    /// item of its name.
    pub fn beside(&self, domain: &str, path: &[String]) -> Option<Vec<String>> {
        (1..=path.len()).rev().find_map(|depth| {
            let mut full = self.stands_for(domain, &aside(&path[..depth]))?.to_vec();
            full.extend_from_slice(&path[depth..]);
            Some(self.own(domain, &full).unwrap_or(full))
        })
    }

    /// The other names of the item at `path`, those by the fewest re-exports
    /// first.
    pub fn of(&self, domain: &str, path: &[String]) -> Vec<Vec<String>> {
        let mut out: Vec<Vec<String>> = Vec::new();
        // The names found last, each with the re-exports that led to it.
        let mut last = vec![(path.to_vec(), Vec::new())];
        for _ in 0..STEPS {
            for (path, used) in std::mem::take(&mut last) {
                for (name, depth) in self.renamed(domain, &path) {
                    if out.len() >= MAX {
                        break;
                    }
                    let full = [name, &path[depth..]].concat();
                    if used.contains(&name) || out.contains(&full) {
                        continue;
                    }
                    out.push(full.clone());
                    let used = used.iter().copied().chain([name]).collect();
                    last.push((full, used));
                }
            }
        }
        out.iter().map(|path| written(path)).collect()
    }

    /// The re-exports of `path` and of what it is in, each with how many
    /// parts of `path` it stands for.
    fn renamed(&self, domain: &str, path: &[String]) -> Vec<(&[String], usize)> {
        let mut out = Vec::new();
        for depth in (1..=path.len()).rev().filter(|_| !self.names.0.is_empty()) {
            let key = (domain.to_owned(), path[..depth].to_vec());
            let names = self.names.0.get(&key).into_iter().flatten();
            out.extend(names.map(|name| (name.as_slice(), depth)));
        }
        out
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Modules in a circle give an item a name for each way around.
    #[test]
    fn names_through_many_modules() {
        let path = |parts: &[&str]| parts.iter().map(|p| (*p).to_owned()).collect::<Vec<_>>();
        let mut names = Names::default();
        for i in 0..40 {
            let (module, next) = (format!("m{i}"), format!("m{}", (i + 1) % 40));
            let key = ("lua".to_owned(), path(&[&next]));
            names.names.0.insert(key, vec![path(&[&module, "next"])]);
        }
        let found = names.of("lua", &path(&["m20", "f"]));
        assert_eq!(found.first(), Some(&path(&["m19", "next", "f"])));
        assert_eq!(found.get(1), Some(&path(&["m18", "next", "next", "f"])));
        assert_eq!(found.len(), STEPS);
    }

    /// Of too many names, those by the fewest links are known.
    #[test]
    fn short_names_come_first() {
        let path = |parts: &[&str]| parts.iter().map(|p| (*p).to_owned()).collect::<Vec<_>>();
        let mut names = Names::default();
        let key = |parts: &[&str]| ("lua".to_owned(), path(parts));
        let links = ["a", "b", "c", "d"].map(|link| path(&["m", link]));
        names.names.0.insert(key(&["m"]), links.to_vec());
        let direct = vec![path(&["m", "g"]), path(&["other"])];
        names.names.0.insert(key(&["m", "f"]), direct);
        let found = names.of("lua", &path(&["m", "f"]));
        assert_eq!(found.len(), MAX);
        // By one link, before any by two.
        for direct in [&["other"][..], &["m", "g"], &["m", "d", "f"]] {
            assert!(found[..6].contains(&path(direct)), "{direct:?}");
        }
    }
}
