//! Finding items by name: every documented item of a site (generated or
//! written by hand), where it is, and how a reference resolves.

use serde::{Deserialize, Serialize};

use crate::model::ItemKind;

/// The anchor id of the item at `path` in `domain`: `py.pkg.mod.Class`.
/// Ids keep their case, since names differ only by case in many languages.
pub fn anchor(domain: &str, path: &[String]) -> String {
    let mut id = String::from(domain);
    for part in path {
        id.push('.');
        id.push_str(part);
    }
    id
}

/// Splits a reference into the parts of a qualified name, at `.` and
/// `::` (`a::b.c` is `a`, `b`, `c`).
pub fn split_name(name: &str) -> Vec<String> {
    name.split("::")
        .flat_map(|p| p.split('.'))
        .filter(|p| !p.is_empty())
        .map(str::to_owned)
        .collect()
}

/// An item's entry in the [`Index`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The domain (language) it belongs to: `py`, `rs`, `cpp`, ...
    pub domain: String,
    /// Its qualified name.
    pub path: Vec<String>,
    /// What it is.
    pub kind: ItemKind,
    /// Its object type, as roles and link targets name it: `classmethod`.
    #[serde(default)]
    pub object_type: String,
    /// The page it is documented on (a source path).
    pub page: String,
    /// Its anchor on that page.
    pub anchor: String,
}

/// Every item known, to resolve references.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Index {
    entries: Vec<Entry>,
}

impl Index {
    /// An empty index.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an entry. The first entry for a name wins when two have the
    /// same domain, path and kind.
    pub fn add(&mut self, entry: Entry) {
        let taken = self
            .entries
            .iter()
            .any(|e| e.domain == entry.domain && e.path == entry.path && e.kind == entry.kind);
        if !taken {
            self.entries.push(entry);
        }
    }

    /// Every entry, in the order added.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Resolves `name` (`Class.method`, `pkg::f`) in `domain`, seen from
    /// `scope` (the qualified name of the module or type the reference is
    /// in): first relative to the scope and each scope around it, then as
    /// the end of exactly one qualified name. Names compare split at `.`
    /// and `::` on both sides, so a part holding one (a header,
    /// `point.h`) is found by its whole name. Only entries `accept` takes
    /// match (`:py:func:` takes functions and methods).
    pub fn resolve(
        &self,
        domain: &str,
        name: &str,
        scope: &[String],
        accept: &dyn Fn(&Entry) -> bool,
    ) -> Resolved<'_> {
        let parts = split_name(name);
        if parts.is_empty() {
            return Resolved::Missing;
        }
        // Each candidate with its path split as a reference is.
        let candidates: Vec<(&Entry, Vec<String>)> = self
            .entries
            .iter()
            .filter(|e| e.domain == domain && accept(e))
            .map(|e| (e, e.path.iter().flat_map(|p| split_name(p)).collect()))
            .collect();
        for depth in (0..=scope.len()).rev() {
            let mut full = scope[..depth].to_vec();
            full.extend(parts.iter().cloned());
            if let Some((entry, _)) = candidates.iter().find(|(_, path)| *path == full) {
                return Resolved::Found(entry);
            }
        }
        let matching: Vec<&Entry> = candidates
            .iter()
            .filter(|(_, path)| path.len() >= parts.len() && path.ends_with(&parts))
            .map(|(e, _)| *e)
            .collect();
        match matching.as_slice() {
            [] => Resolved::Missing,
            [one] => Resolved::Found(one),
            many => Resolved::Ambiguous(many.to_vec()),
        }
    }
}

/// What a reference resolved to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolved<'a> {
    /// One item.
    Found(&'a Entry),
    /// Several items end with the name, none in scope.
    Ambiguous(Vec<&'a Entry>),
    /// Nothing.
    Missing,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, kind: ItemKind) -> Entry {
        let path = split_name(path);
        Entry {
            domain: "py".into(),
            anchor: anchor("py", &path),
            object_type: kind.objtype("py").to_owned(),
            path,
            kind,
            page: "api/pkg.md".into(),
        }
    }

    fn index() -> Index {
        let mut index = Index::new();
        index.add(entry("pkg.mod.Class", ItemKind::Class));
        index.add(entry("pkg.mod.Class.run", ItemKind::Method));
        index.add(entry("pkg.mod.run", ItemKind::Function));
        index.add(entry("pkg.other.Class", ItemKind::Class));
        index
    }

    fn found(r: Resolved<'_>) -> String {
        match r {
            Resolved::Found(e) => e.anchor.clone(),
            other => format!("{other:?}"),
        }
    }

    #[test]
    fn names_resolve_in_scope_then_by_suffix() {
        let index = index();
        let scope = split_name("pkg.mod.Class");
        // In the class, `run` is its method; in the module, the function.
        assert_eq!(
            found(index.resolve("py", "run", &scope, &|_| true)),
            "py.pkg.mod.Class.run"
        );
        assert_eq!(
            found(index.resolve("py", "run", &split_name("pkg.mod"), &|_| true)),
            "py.pkg.mod.run"
        );
        let functions = [ItemKind::Function];
        assert_eq!(
            found(index.resolve("py", "run", &scope, &|e: &Entry| {
                functions.contains(&e.kind)
            })),
            "py.pkg.mod.run"
        );
        assert_eq!(
            found(index.resolve("py", "pkg::other::Class", &[], &|_| true)),
            "py.pkg.other.Class"
        );
        assert!(
            matches!(index.resolve("py", "Class", &[], &|_| true), Resolved::Ambiguous(v) if v.len() == 2)
        );
        assert_eq!(
            index.resolve("rs", "run", &[], &|_| true),
            Resolved::Missing
        );
        assert_eq!(index.resolve("py", "", &[], &|_| true), Resolved::Missing);
    }

    /// A name part may hold a separator (a header, `point.h`): it is found
    /// by its whole name, in scope or by suffix.
    #[test]
    fn names_with_separators_in_a_part_resolve() {
        let mut index = Index::new();
        let at = |path: &[&str], kind| {
            let path: Vec<String> = path.iter().map(|p| (*p).to_owned()).collect();
            Entry {
                domain: "c".into(),
                anchor: anchor("c", &path),
                object_type: "header".into(),
                path,
                kind,
                page: "api/c/point.h.md".into(),
            }
        };
        index.add(at(&["point.h"], ItemKind::Module));
        index.add(at(&["point"], ItemKind::Struct));
        index.add(at(&["geo", "shapes.hpp"], ItemKind::Module));
        assert_eq!(
            found(index.resolve("c", "point.h", &[], &|_| true)),
            "c.point.h"
        );
        assert_eq!(
            found(index.resolve("c", "point", &[], &|_| true)),
            "c.point"
        );
        assert_eq!(
            found(index.resolve("c", "shapes.hpp", &[], &|_| true)),
            "c.geo.shapes.hpp"
        );
        assert_eq!(
            found(index.resolve("c", "shapes.hpp", &split_name("geo"), &|_| true)),
            "c.geo.shapes.hpp"
        );
    }
}
