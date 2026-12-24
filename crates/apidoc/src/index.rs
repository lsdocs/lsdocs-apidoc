//! Finding items by name: every documented item of a site (generated or
//! written by hand), where it is, and how a reference resolves.

use std::borrow::Cow;
use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::model::ItemKind;

/// The anchor id of the item at `path` in `domain`: `py.pkg.mod.Class`.
/// Ids keep their case, since names differ only by case in many languages.
/// They hold no whitespace, which HTML does not allow in one: `Map<K, V>` is
/// `Map<K,V>`, `operator bool` is `operator-bool`.
pub fn anchor(domain: &str, path: &[String]) -> String {
    let mut id = String::from(domain);
    for part in path {
        id.push('.');
        let part = part.replace(", ", ",");
        id.extend(
            part.chars()
                .map(|c| if c.is_whitespace() { '-' } else { c }),
        );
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
#[serde(from = "Entries")]
pub struct Index {
    entries: Vec<Entry>,
    /// The positions of the entries of each path.
    #[serde(skip)]
    by_path: HashMap<Vec<String>, Vec<usize>>,
    /// The positions of the entries whose path ends with each part, as
    /// written or with its separators split (`point.h` also by `h`).
    #[serde(skip)]
    by_last: HashMap<String, Vec<usize>>,
}

/// An [`Index`] as it is written.
#[derive(Deserialize)]
struct Entries {
    entries: Vec<Entry>,
}

impl From<Entries> for Index {
    fn from(written: Entries) -> Self {
        let mut index = Self::new();
        for entry in written.entries {
            index.push(entry);
        }
        index
    }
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
            .at(&entry.domain, &entry.path)
            .any(|e| e.kind == entry.kind);
        if !taken {
            self.push(entry);
        }
    }

    fn push(&mut self, entry: Entry) {
        let at = self.entries.len();
        self.by_path.entry(entry.path.clone()).or_default().push(at);
        let whole = entry.path.last().cloned();
        let split = entry
            .path
            .iter()
            .rev()
            .find_map(|part| split_name(part).pop());
        if split != whole {
            self.by_last
                .entry(split.unwrap_or_default())
                .or_default()
                .push(at);
        }
        self.by_last
            .entry(whole.unwrap_or_default())
            .or_default()
            .push(at);
        self.entries.push(entry);
    }

    /// The entries of `domain` at `path`, in the order added.
    pub fn at(&self, domain: &str, path: &[String]) -> impl Iterator<Item = &Entry> {
        self.by_path
            .get(path)
            .into_iter()
            .flatten()
            .filter_map(|&i| self.entries.get(i))
            .filter(move |e| e.domain == domain)
    }

    /// Every entry, in the order added.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// What `name` is in `scope`, or else in the nearest scope around it that
    /// has it: the first part of [`Index::resolve`].
    pub fn in_scope(
        &self,
        domain: &str,
        name: &str,
        scope: &[String],
        accept: &dyn Fn(&Entry) -> bool,
    ) -> Option<&Entry> {
        let parts = split_name(name);
        if parts.is_empty() {
            return None;
        }
        (0..=scope.len()).rev().find_map(|depth| {
            let mut full = scope[..depth].to_vec();
            full.extend(parts.iter().cloned());
            self.at(domain, &full).find(|e| accept(e))
        })
    }

    /// Resolves `name` (`Class.method`, `pkg::f`) in `domain`, seen from
    /// `scope` (the qualified name of the module or type the reference is
    /// in): first relative to the scope and each scope around it, then as
    /// the end of exactly one qualified name. A name not found as
    /// written is looked up again with each part holding `.` or `::`
    /// split, as the reference is, so a header (`point.h`) is found by its
    /// whole name without shadowing a member (`h` of `struct rect`). Only
    /// entries `accept` takes match (`:py:func:` takes functions and methods).
    pub fn resolve(
        &self,
        domain: &str,
        name: &str,
        scope: &[String],
        accept: &dyn Fn(&Entry) -> bool,
    ) -> Resolved<'_> {
        let parts = split_name(name);
        let Some(last) = parts.last() else {
            return Resolved::Missing;
        };
        if let Some(entry) = self.in_scope(domain, name, scope, accept) {
            return Resolved::Found(entry);
        }
        // Whatever the name is the end of ends with its last part.
        let candidates: Vec<&Entry> = self
            .by_last
            .get(last)
            .into_iter()
            .flatten()
            .filter_map(|&i| self.entries.get(i))
            .filter(|e| e.domain == domain && accept(e))
            .collect();
        let found = lookup(
            &parts,
            scope,
            candidates
                .iter()
                .map(|e| (*e, Cow::Borrowed(e.path.as_slice()))),
        );
        if !matches!(found, Resolved::Missing) {
            return found;
        }
        // Then with each part holding a separator split, as the reference is.
        let split = candidates
            .iter()
            .filter(|e| e.path.iter().any(|p| p.contains('.') || p.contains("::")))
            .map(|e| {
                (
                    *e,
                    Cow::Owned(e.path.iter().flat_map(|p| split_name(p)).collect()),
                )
            });
        lookup(&parts, scope, split)
    }
}

/// Looks `parts` up among `candidates` (each with the path it compares
/// by): in `scope` and each scope around it, then by suffix.
fn lookup<'a>(
    parts: &[String],
    scope: &[String],
    candidates: impl Iterator<Item = (&'a Entry, Cow<'a, [String]>)>,
) -> Resolved<'a> {
    let candidates: Vec<(&Entry, Cow<'a, [String]>)> = candidates.collect();
    for depth in (0..=scope.len()).rev() {
        let mut full = scope[..depth].to_vec();
        full.extend(parts.iter().cloned());
        if let Some((entry, _)) = candidates.iter().find(|(_, path)| **path == *full) {
            return Resolved::Found(entry);
        }
    }
    let matching: Vec<&Entry> = candidates
        .iter()
        .filter(|(_, path)| path.len() >= parts.len() && path.ends_with(parts))
        .map(|(e, _)| *e)
        .collect();
    match matching.as_slice() {
        [] => Resolved::Missing,
        [one] => Resolved::Found(one),
        // Names of one item.
        [first, others @ ..]
            if !first.anchor.is_empty()
                && others.iter().all(|e| {
                    e.anchor == first.anchor && e.page == first.page && e.kind == first.kind
                }) =>
        {
            Resolved::Found(first)
        }
        many => Resolved::Ambiguous(many.to_vec()),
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

    #[test]
    fn anchor_has_no_whitespace() {
        let path = ["geo", "Map<K, V>", "operator unsigned int"].map(str::to_owned);
        assert_eq!(
            anchor("cpp", &path),
            "cpp.geo.Map<K,V>.operator-unsigned-int"
        );
    }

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

    /// What [`Index::resolve`] answers, looking through every entry.
    fn scan<'a>(index: &'a Index, name: &str, scope: &[String]) -> Resolved<'a> {
        let parts = split_name(name);
        let whole = index
            .entries()
            .iter()
            .map(|e| (e, Cow::Borrowed(e.path.as_slice())));
        let found = lookup(&parts, scope, whole);
        if !matches!(found, Resolved::Missing) {
            return found;
        }
        let split = index.entries().iter().map(|e| {
            (
                e,
                Cow::Owned(e.path.iter().flat_map(|p| split_name(p)).collect()),
            )
        });
        lookup(&parts, scope, split)
    }

    #[test]
    fn suffix_lookup_agrees_with_a_scan() {
        let mut index = Index::new();
        for i in 0..300 {
            let path = format!("pkg.m{}.C{}.f{}", i % 7, i % 11, i % 13);
            index.add(entry(&path, ItemKind::Method));
        }
        for (path, kind) in [
            ("geo/point.h", ItemKind::Module),
            ("point", ItemKind::Struct),
            ("x::", ItemKind::Function),
        ] {
            index.add(Entry {
                path: vec![path.to_owned()],
                ..entry(path, kind)
            });
        }
        let names = [
            "f3",
            "C2.f3",
            "m1.C2.f3",
            "m1.C1.f1",
            "point.h",
            "geo/point.h",
            "h",
            "x",
            "nope",
        ];
        for name in names {
            for scope in ["", "pkg.m1.C2", "pkg.m1"] {
                let scope = split_name(scope);
                assert_eq!(
                    index.resolve("py", name, &scope, &|_| true),
                    scan(&index, name, &scope),
                    "{name} in {scope:?}"
                );
            }
        }
    }

    /// Slow without an index of the last parts: run by hand.
    #[test]
    #[ignore = "a measurement"]
    fn resolving_does_not_scan() {
        let mut index = Index::new();
        for i in 0..50_000 {
            index.add(entry(&format!("pkg.m{}.f{i}", i % 100), ItemKind::Function));
        }
        let started = std::time::Instant::now();
        for i in 0..50_000 {
            let name = format!("f{i}");
            assert!(matches!(
                index.resolve("py", &name, &[], &|_| true),
                Resolved::Found(_)
            ));
        }
        let took = started.elapsed();
        assert!(took.as_secs() < 2, "{took:?}");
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
        // Headers are named by their path from the include directory.
        index.add(at(&["point.h"], ItemKind::Module));
        index.add(at(&["point"], ItemKind::Struct));
        index.add(at(&["geo/shapes.hpp"], ItemKind::Module));
        assert_eq!(
            found(index.resolve("c", "point.h", &[], &|_| true)),
            "c.point.h"
        );
        assert_eq!(
            found(index.resolve("c", "point", &[], &|_| true)),
            "c.point"
        );
        assert_eq!(
            found(index.resolve("c", "geo/shapes.hpp", &[], &|_| true)),
            "c.geo/shapes.hpp"
        );
    }

    /// A name found as written wins over one that matches only once split:
    /// the member `rect.h` is not the header `rect.h`'s, nor is `h`.
    #[test]
    fn exact_names_win_over_split_names() {
        let mut index = Index::new();
        let at = |path: &[&str], kind: ItemKind| {
            let path: Vec<String> = path.iter().map(|p| (*p).to_owned()).collect();
            Entry {
                domain: "c".into(),
                anchor: anchor("c", &path),
                object_type: kind.objtype("c").to_owned(),
                path,
                kind,
                page: "api/c/rect.h.md".into(),
            }
        };
        index.add(at(&["rect.h"], ItemKind::Module));
        index.add(at(&["other.h"], ItemKind::Module));
        index.add(at(&["rect"], ItemKind::Struct));
        index.add(at(&["rect", "h"], ItemKind::Field));
        let rect = split_name("rect");
        let kind = |r: Resolved<'_>| match r {
            Resolved::Found(e) => format!("{:?}", e.kind),
            other => format!("{other:?}"),
        };
        assert_eq!(kind(index.resolve("c", "rect.h", &[], &|_| true)), "Field");
        assert_eq!(kind(index.resolve("c", "h", &rect, &|_| true)), "Field");
        assert_eq!(kind(index.resolve("c", "h", &[], &|_| true)), "Field");
    }
}
