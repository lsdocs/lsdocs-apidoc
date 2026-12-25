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
/// `::` (`a::b.c` is `a`, `b`, `c`). Arguments in angle brackets are part of
/// a name, spaced in one way however they are written: `Vec< T* >` is
/// `Vec<T *>`.
pub fn split_name(name: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut at = 0;
    while let Some(c) = name[at..].chars().next() {
        let rest = &name[at..];
        let last = parts.len() - 1;
        if c == '<'
            && !matches!(parts[last].trim_end(), "operator" | "operator<")
            && let Some(end) = end_of_arguments(rest)
        {
            parts[last].push('<');
            parts[last].push_str(&spaced(&rest[1..end - 1]));
            parts[last].push('>');
            at += end;
        } else if c == '.' || rest.starts_with("::") {
            parts.push(String::new());
            at += if c == '.' { 1 } else { 2 };
        } else {
            parts[last].push(c);
            at += c.len_utf8();
        }
    }
    parts.retain(|p| !p.is_empty());
    parts
}

/// Where the arguments in angle brackets that `text` starts with end, after
/// the last bracket. One in other brackets or quotes, or that is part of an
/// operator (`<=`), opens or closes nothing.
pub fn end_of_arguments(text: &str) -> Option<usize> {
    let mut angles = 0usize;
    let mut others = 0usize;
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        let rest = &text[at..];
        if let Some(length) = quoted(rest) {
            at += length;
            continue;
        }
        let operator = ["<=>", "->", "<=", "<<", ">="]
            .iter()
            .find(|o| rest.starts_with(**o));
        if let Some(operator) = operator
            && angles > 0
        {
            at += operator.len();
            continue;
        }
        match c {
            '(' | '[' | '{' => others += 1,
            ')' | ']' | '}' => others = others.checked_sub(1)?,
            '<' if others == 0 => angles += 1,
            '>' if others == 0 => angles = angles.checked_sub(1)?,
            _ => {}
        }
        at += c.len_utf8();
        if angles == 0 {
            return (c == '>').then_some(at);
        }
    }
    None
}

/// How long the string or character that `text` starts with is, if it does:
/// `'a` alone is a lifetime.
fn quoted(text: &str) -> Option<usize> {
    let quote = text.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let mut inside = text[1..].char_indices();
    let mut count = 0;
    while let Some((at, c)) = inside.next() {
        if c == quote {
            return (count > 0 || quote == '"').then_some(at + 2);
        }
        if c == '\\' {
            inside.next();
        } else if quote == '\'' && count > 0 {
            return None;
        }
        count += 1;
    }
    None
}

/// The arguments `text` with spaces only between words, after a comma, and
/// before a `*`, `&` or `const` that follows a type. What is quoted stays as it is.
fn spaced(text: &str) -> String {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        if c.is_whitespace() {
            space = true;
            at += c.len_utf8();
            continue;
        }
        if let Some(last) = out.chars().next_back() {
            let qualifier = ["const", "volatile"].iter().any(|q| {
                let after = text[at..].strip_prefix(q);
                after.is_some_and(|a| !a.starts_with(is_word))
            });
            let words = space && is_word(last) && is_word(c) || last == '>' && qualifier;
            let pointer = matches!(c, '*' | '&') && (is_word(last) || last == '>');
            if last == ',' || words || pointer {
                out.push(' ');
            }
        }
        let length = quoted(&text[at..]).unwrap_or(c.len_utf8());
        out.push_str(&text[at..at + length]);
        at += length;
        space = false;
    }
    out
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
    /// written is looked up again with each part read as the reference is, split
    /// where it holds `.` or `::`, so a header (`point.h`) is found by its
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
            .filter(|e| {
                let whole = |p: &String| !(p.contains(['.', '<']) || p.contains("::"));
                !e.path.iter().all(whole)
            })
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

    /// What is in angle brackets is part of the name, however it is
    /// spaced; the ones of an operator are not brackets.
    #[test]
    fn names_with_arguments() {
        let split = |name: &str| split_name(name);
        assert_eq!(split("geo::Vec<bool>"), ["geo", "Vec<bool>"]);
        assert_eq!(split("Vec<std::string>::at"), ["Vec<std::string>", "at"]);
        assert_eq!(split("Map< K,V< int > >"), ["Map<K, V<int>>"]);
        for spelling in ["Vec<T*>", "Vec<T *>", "Vec< T  * >"] {
            assert_eq!(split(spelling), ["Vec<T *>"]);
        }
        assert_eq!(split("F<const  T&, V<T>*>"), ["F<const T &, V<T> *>"]);
        assert_eq!(split("A<(1>2)>::b"), ["A<(1>2)>", "b"]);
        assert_eq!(split("F<X<sizeof(a->b)>>"), ["F<X<sizeof(a->b)>>"]);
        for operator in ["operator<", "operator<<", "operator<=>", "operator->"] {
            assert_eq!(split(&format!("V::{operator}")), ["V", operator]);
        }
        assert_eq!(split("V<int>::operator<"), ["V<int>", "operator<"]);
        // Operators and what is quoted close nothing.
        for (written, name) in [
            (
                "Tr<T, sizeof(T) <= sizeof(std::i64)>",
                "Tr<T, sizeof(T)<=sizeof(std::i64)>",
            ),
            ("Sh<1 << 3>", "Sh<1<<3>"),
            ("Ge<N >= 3>", "Ge<N>=3>"),
            ("Ge<(a <=> b) == 0>", "Ge<(a<=>b)==0>"),
            ("Sw<a <=> b>", "Sw<a<=>b>"),
            ("Esc< '<' >", "Esc<'<'>"),
            ("Esc<'>', '\\''>", "Esc<'>', '\\''>"),
            ("Esc<'('>", "Esc<'('>"),
            ("Esc<' '>", "Esc<' '>"),
            ("Str<\"a  >\\\" b\">", "Str<\"a  >\\\" b\">"),
            // Lifetimes are not quoted.
            ("Cow<'a,'b, str>", "Cow<'a, 'b, str>"),
            ("V<geo::V<int>const>", "V<geo::V<int> const>"),
            ("G<(1 > constant)>", "G<(1>constant)>"),
            ("n<1'000>", "n<1'000>"),
        ] {
            assert_eq!(split(written), [name], "{written}");
            assert_eq!(split(name), [name]);
        }
        assert_eq!(split("a<b.c"), ["a<b", "c"]);
        assert_eq!(split("a.b::c"), ["a", "b", "c"]);
    }

    /// A specialization is found by its arguments, and is not its template.
    #[test]
    fn names_with_arguments_resolve() {
        let mut index = Index::new();
        for path in [
            &["geo", "Vec"][..],
            &["geo", "Vec", "at"],
            &["geo", "Vec<geo::Circle>"],
            &["geo", "Vec<geo::Circle>", "at"],
            // As a language wrote it.
            &["geo", "Map<K,V>"],
        ] {
            let path: Vec<String> = path.iter().map(|p| (*p).to_owned()).collect();
            index.add(Entry {
                domain: "cpp".into(),
                anchor: anchor("cpp", &path),
                object_type: "class".into(),
                path,
                kind: ItemKind::Class,
                page: "a.md".into(),
            });
        }
        let at = |name: &str| found(index.resolve("cpp", name, &[], &|_| true)).to_owned();
        assert_eq!(at("Vec"), "cpp.geo.Vec");
        assert_eq!(at("Vec< geo::Circle >"), "cpp.geo.Vec<geo::Circle>");
        assert_eq!(at("Vec<geo::Circle>::at"), "cpp.geo.Vec<geo::Circle>.at");
        assert_eq!(at("geo::Vec::at"), "cpp.geo.Vec.at");
        assert_eq!(at("Map<K, V>"), "cpp.geo.Map<K,V>");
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
