//! Puts the documentation of other items where the tags of a doc comment
//! ask for it (`\copydoc`, `{@inheritDoc}`), before anything reads it.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use lsdocs_apidoc::docstring::{CopyTag, copied, copy_tags, without_parameters};
use lsdocs_apidoc::index::{Entry, split_name};
use lsdocs_apidoc::{
    DocNode, DocSpan, Index, Item, ItemKind, RecordedNode, Resolved, Visibility, placeholder,
};
use lsdocs_plugin_sdk::doctree::Span;
use lsdocs_plugin_sdk::protocol::Diagnostic;
use lsdocs_plugin_sdk::{Context, PluginError, PluginResult};

use crate::names::Names;
use crate::render::{has_fences, origin_path, token_at};
use crate::syntax::{self, FileSyntax};
use crate::{Family, Language, Options, language_of, warning};

/// An item, as far as copying goes.
struct Source {
    domain: String,
    path: Vec<String>,
    kind: ItemKind,
    bases: Vec<String>,
    docs: Option<String>,
    map: Vec<DocSpan>,
    nodes: Vec<RecordedNode>,
    file: Option<String>,
    syntax: FileSyntax,
    /// Whether it is documented: its problems are reported.
    documented: bool,
    progress: Progress,
}

#[derive(Clone, Copy, PartialEq)]
enum Progress {
    Waiting,
    Open,
    Done,
}

/// Every item, and how names find them.
struct Sources<'f, F> {
    family: &'f F,
    all: Vec<Source>,
    /// By the last part of their names, as a reference splits them.
    indexes: BTreeMap<String, Index>,
    /// The items of a path.
    at: BTreeMap<(String, Vec<String>), Vec<usize>>,
    root: Option<String>,
    diagnostics: Vec<Diagnostic>,
}

/// What a tag's name stands for.
enum Target {
    Item(usize),
    /// Something that is not extracted, so what it says is not known.
    Elsewhere,
    Missing,
    Ambiguous,
}

/// Replaces the tags in the doc comments of `items` with what they stand
/// for, and says what could not be.
pub(crate) fn expand<F: Family>(
    family: &F,
    options: &Options,
    ctx: &Context,
    items: &mut [Item],
) -> PluginResult<Vec<Diagnostic>> {
    let has_tag = |docs: &str| {
        let docs = docs.to_ascii_lowercase();
        ["copydoc", "copybrief", "copydetails", "@inheritdoc"]
            .iter()
            .any(|tag| docs.contains(tag))
    };
    let any = items
        .iter()
        .flat_map(Item::walk)
        .any(|i| i.docs.as_deref().is_some_and(has_tag));
    if !any {
        return Ok(Vec::new());
    }
    let mut sources = Sources {
        family,
        all: Vec::new(),
        indexes: BTreeMap::new(),
        at: BTreeMap::new(),
        root: ctx.project().root.clone(),
        diagnostics: Vec::new(),
    };
    for top in items.iter() {
        let domain = top.domain.as_deref().unwrap_or_default();
        let Some(language) = language_of(family, domain) else {
            continue;
        };
        let entries = syntax::read_entries(ctx.settings(), language.entries_option())
            .map_err(PluginError::new)?;
        sources.add(top, domain, options.private, true, &|file| {
            entries.resolve(
                file,
                (options.doc_format.as_deref(), options.doc_style),
                (language.doc_format(), language.doc_style()),
            )
        });
    }
    sources.add_names(&Names::read(family, items));
    for i in 0..sources.all.len() {
        sources.expand(i);
    }
    let mut done = sources.all.into_iter();
    for top in items.iter_mut() {
        if language_of(family, top.domain.as_deref().unwrap_or_default()).is_some() {
            put_back(top, &mut done);
        }
    }
    Ok(sources.diagnostics)
}

/// Gives `item` and its members their doc comments, in the order
/// [`Sources::add`] took them.
fn put_back(item: &mut Item, done: &mut impl Iterator<Item = Source>) {
    if let Some(source) = done.next() {
        item.docs = source.docs;
        item.docs_map = source.map;
        item.docs_nodes = source.nodes;
    }
    for member in &mut item.members {
        put_back(member, done);
    }
}

impl<F: Family> Sources<'_, F> {
    fn add(
        &mut self,
        item: &Item,
        domain: &str,
        private: bool,
        documented: bool,
        syntax: &dyn Fn(Option<&str>) -> FileSyntax,
    ) {
        let documented = documented && (private || item.visibility == Visibility::Public);
        let file = item.location.as_ref().map(|l| l.file.clone());
        let key = file
            .as_ref()
            .map(|f| syntax::file_key(self.root.as_deref(), f));
        // A re-export says nothing of its own.
        let last = item
            .path
            .last()
            .filter(|_| item.reexport_of.is_none())
            .map(|n| split_name(n));
        if let Some(last) = last.and_then(|mut parts| parts.pop()) {
            self.indexes.entry(last).or_default().add(Entry {
                domain: domain.to_owned(),
                path: item.path.clone(),
                kind: item.kind.clone(),
                object_type: String::new(),
                page: String::new(),
                anchor: lsdocs_apidoc::anchor(domain, &item.path),
            });
        }
        self.at
            .entry((domain.to_owned(), item.path.clone()))
            .or_default()
            .push(self.all.len());
        self.all.push(Source {
            domain: domain.to_owned(),
            path: item.path.clone(),
            kind: item.kind.clone(),
            bases: item.bases.clone(),
            docs: item.docs.clone(),
            map: item.docs_map.clone(),
            nodes: item.docs_nodes.clone(),
            syntax: syntax(key.as_deref()),
            file,
            documented,
            progress: Progress::Waiting,
        });
        for member in &item.members {
            self.add(member, domain, private, documented, syntax);
        }
    }

    /// Makes every item known by its other names too.
    fn add_names(&mut self, names: &Names) {
        for i in 0..self.all.len() {
            let source = &self.all[i];
            for path in names.of(&source.domain, &source.path) {
                let last = path.last().and_then(|n| split_name(n).pop());
                if let Some(last) = last {
                    self.indexes.entry(last).or_default().add(Entry {
                        domain: source.domain.clone(),
                        path: path.clone(),
                        kind: source.kind.clone(),
                        object_type: String::new(),
                        page: String::new(),
                        anchor: lsdocs_apidoc::anchor(&source.domain, &source.path),
                    });
                }
                self.at
                    .entry((source.domain.clone(), path))
                    .or_default()
                    .push(i);
            }
        }
    }

    /// What `name` is, seen from `scope`, in `domain`; only an entry
    /// `accept` takes.
    fn resolve(
        &self,
        domain: &str,
        name: &str,
        scope: &[String],
        accept: &dyn Fn(&Entry) -> bool,
    ) -> Resolved<'_> {
        split_name(name)
            .last()
            .and_then(|last| self.indexes.get(last))
            .map_or(Resolved::Missing, |index| {
                index.resolve(domain, name, scope, accept)
            })
    }

    /// The item at `path` in `domain`, of `kind` if one is given: the first
    /// with documentation, or else the first.
    fn item_at(&self, domain: &str, path: &[String], kind: Option<&ItemKind>) -> Option<usize> {
        let items = self.at.get(&(domain.to_owned(), path.to_vec()))?;
        let fits = |i: &&usize| kind.is_none_or(|kind| self.all[**i].kind == *kind);
        items
            .iter()
            .filter(fits)
            .find(|i| self.has_docs(**i))
            .or_else(|| items.iter().find(fits))
            .copied()
    }

    fn has_docs(&self, i: usize) -> bool {
        let docs = self.all[i].docs.as_deref();
        docs.is_some_and(|d| !d.trim().is_empty())
    }

    /// The item `name` is, seen from `scope`, in the domain of the one at
    /// `of` or those it falls back to; never that one itself.
    fn find(&self, of: usize, name: &str, scope: &[String]) -> Target {
        let of = &self.all[of];
        let fallback = language_of(self.family, &of.domain)
            .map(|l| l.vocabulary().fallback)
            .unwrap_or_default();
        let own = lsdocs_apidoc::anchor(&of.domain, &of.path);
        let accept = |e: &Entry| e.anchor != own || e.kind != of.kind;
        for domain in std::iter::once(&of.domain).chain(&fallback) {
            match self.resolve(domain, name, scope, &accept) {
                Resolved::Found(e) => {
                    return self
                        .item_at(&e.domain, &e.path, Some(&e.kind))
                        .map_or(Target::Missing, Target::Item);
                }
                Resolved::Ambiguous(_) => return Target::Ambiguous,
                Resolved::Missing => {}
            }
        }
        Target::Missing
    }

    /// The item that the one at `i` overrides, or for a type extends.
    fn overridden(&self, i: usize) -> Target {
        let source = &self.all[i];
        let (scope, name) = match source.path.split_last() {
            Some((name, scope)) => (scope, name),
            None => return Target::Missing,
        };
        // A member is its class's.
        let member_of = self
            .item_at(&source.domain, scope, None)
            .filter(|&class| !self.all[class].bases.is_empty() && source.bases.is_empty());
        let mut waiting = std::collections::VecDeque::from([member_of.unwrap_or(i)]);
        let mut seen = BTreeSet::new();
        let mut elsewhere = false;
        while let Some(at) = waiting.pop_front() {
            if !seen.insert(at) {
                continue;
            }
            let class = &self.all[at];
            for base in &class.bases {
                let base = base.split(['<', '(']).next().unwrap_or_default().trim();
                let base = base.rsplit(char::is_whitespace).next().unwrap_or_default();
                let scope = &class.path[..class.path.len().saturating_sub(1)];
                let Target::Item(base) = self.find(at, base, scope) else {
                    elsewhere = true;
                    continue;
                };
                let found = if member_of.is_some() {
                    let base = &self.all[base];
                    let mut path = base.path.clone();
                    path.push(name.clone());
                    self.item_at(&base.domain, &path, None)
                } else {
                    Some(base)
                };
                match found.filter(|&i| self.has_docs(i)) {
                    Some(found) => return Target::Item(found),
                    None => waiting.push_back(base),
                }
            }
        }
        if elsewhere {
            Target::Elsewhere
        } else {
            Target::Missing
        }
    }

    /// Replaces the tags of the item at `i`.
    fn expand(&mut self, i: usize) {
        if self.all[i].progress != Progress::Waiting {
            return;
        }
        self.all[i].progress = Progress::Open;
        let style = self.all[i].syntax.style;
        let fences = has_fences(&self.all[i].syntax);
        let tags = self.all[i]
            .docs
            .as_deref()
            .map(|d| copy_tags(d, style, fences))
            .unwrap_or_default();
        // From the last, so that the others stay where they are.
        for tag in tags.iter().rev() {
            let target = match &tag.target {
                None => self.overridden(i),
                Some(name) => {
                    let source = &self.all[i];
                    self.find(i, &name_of(name, &source.nodes), &source.path)
                }
            };
            let target = match target {
                Target::Item(target) => {
                    self.expand(target);
                    target
                }
                Target::Elsewhere => {
                    self.replace(i, tag.range.clone(), "", "");
                    continue;
                }
                Target::Ambiguous => {
                    let name = tag.target.as_deref().unwrap_or_default();
                    let problem = format!(
                        "several items are named `{}`, so the documentation of none is copied",
                        name_of(name, &self.all[i].nodes)
                    );
                    self.report(i, tag, &problem);
                    self.replace(i, tag.range.clone(), "", "");
                    continue;
                }
                Target::Missing => {
                    let problem = match &tag.target {
                        Some(name) => format!(
                            "no item `{}` to copy the documentation of",
                            name_of(name, &self.all[i].nodes)
                        ),
                        None => "it overrides nothing whose documentation it could copy".into(),
                    };
                    self.report(i, tag, &problem);
                    self.replace(i, tag.range.clone(), "", "");
                    continue;
                }
            };
            let from = &self.all[target];
            if from.progress == Progress::Open {
                self.report(i, tag, "copies its own documentation");
                self.replace(i, tag.range.clone(), "", "");
                continue;
            }
            if from.syntax != self.all[i].syntax && from.docs.is_some() {
                let problem = format!(
                    "the documentation of `{}` is in another syntax, so it is not copied",
                    from.path.join(self.separator(&from.domain))
                );
                self.report(i, tag, &problem);
                self.replace(i, tag.range.clone(), "", "");
                continue;
            }
            let docs = from.docs.clone().unwrap_or_default();
            let own = self.all[i].docs.clone().unwrap_or_default();
            let (text, end) = copied(&docs, tag.part, &own, style, fences);
            let nodes = self.nodes_for(i, target);
            let base = self.all[i].nodes.len();
            self.all[i].nodes.extend(nodes);
            self.replace(
                i,
                tag.range.clone(),
                &renumber(&text, base),
                &renumber(&end, base),
            );
        }
        self.all[i].progress = Progress::Done;
    }

    fn separator(&self, domain: &str) -> &str {
        language_of(self.family, domain).map_or(".", |l| l.separator())
    }

    /// The nodes of the item at `from` for the one at `to`: a reference
    /// that would not find the same item there is written out.
    fn nodes_for(&self, to: usize, from: usize) -> Vec<RecordedNode> {
        let (to, from) = (&self.all[to], &self.all[from]);
        let mut nodes = from.nodes.clone();
        for recorded in &mut nodes {
            let DocNode::Role {
                domain,
                target,
                title,
                ..
            } = &mut recorded.node
            else {
                continue;
            };
            let name = without_parameters(target);
            let find = |scope: &[String]| match self.resolve(domain, name, scope, &|_| true) {
                Resolved::Found(e) => Some(&e.path),
                _ => None,
            };
            if let Some(path) = find(&from.path)
                && find(&to.path) != Some(path)
            {
                let full = path.join(self.separator(domain));
                title.get_or_insert_with(|| target.clone());
                *target = full;
            }
        }
        nodes
    }

    /// Warns about `tag` of the item at `i`, if that is documented.
    fn report(&mut self, i: usize, tag: &CopyTag, problem: &str) {
        let source = &self.all[i];
        if !source.documented {
            return;
        }
        let name = source.path.join(self.separator(&source.domain));
        let span = span_of(&source.map, &tag.range);
        let mut diagnostic = warning(span, format!("`{name}`: {problem}"));
        if span.is_some() {
            diagnostic.source = source
                .file
                .as_ref()
                .map(|f| origin_path(self.root.as_deref(), f));
        }
        self.diagnostics.push(diagnostic);
    }

    /// Puts `text` in place of `range` of the doc comment of the item at
    /// `i`, as paragraphs of its own, and `end` at its end. What is new
    /// comes from nowhere in its file.
    fn replace(&mut self, i: usize, range: Range<usize>, text: &str, end: &str) {
        let source = &mut self.all[i];
        let Some(docs) = &mut source.docs else {
            return;
        };
        let text = if text.is_empty() {
            Cow::Borrowed("")
        } else {
            Cow::Owned(format!("\n\n{text}\n\n"))
        };
        source.map = shifted(&source.map, &range, text.len());
        docs.replace_range(range, &text);
        if !end.is_empty() {
            docs.push_str("\n\n");
            docs.push_str(end);
        }
    }
}

/// The name a tag gives: an extractor may have read it as a reference. It
/// is without parameters, template arguments and TSDoc's selectors
/// (`(run:instance)`) and package. In JSDoc, `#` names a member.
fn name_of(written: &str, nodes: &[RecordedNode]) -> String {
    let name = match token_at(written).and_then(|(i, _)| nodes.get(i)) {
        Some(RecordedNode {
            node: DocNode::Role { target, .. },
            ..
        }) => target,
        _ => written,
    };
    // `@scope/package#name`, `package/path#name`.
    let name = match name.split_once('#') {
        Some((package, name)) if package.contains('/') => name,
        _ => name,
    };
    let mut out = String::new();
    let mut rest = name;
    // `(name:selector)`, but not parameters (`(ns::T)`).
    while let Some((before, after)) = rest.split_once('(')
        && let Some((inside, after)) = after.split_once(')')
        && let Some((name, selector)) = inside.split_once(':')
        && !selector.contains([':', ',', ' '])
    {
        out.push_str(before);
        out.push_str(name);
        rest = after;
    }
    out.push_str(rest);
    let name = without_parameters(&out);
    let name = if name.contains("operator") {
        name.to_owned()
    } else {
        without_arguments(name)
    };
    name.trim_start_matches('#').replace('#', ".")
}

/// `name` without what is in angle brackets (`Vec<int>::at`).
fn without_arguments(name: &str) -> String {
    let mut depth = 0usize;
    name.chars()
        .filter(|c| {
            match c {
                '<' => depth += 1,
                '>' => {
                    depth = depth.saturating_sub(1);
                    return false;
                }
                _ => {}
            }
            depth == 0
        })
        .collect()
}

/// `text` with its placeholders `by` further on.
fn renumber(text: &str, by: usize) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let len = match token_at(rest) {
            Some((i, len)) => {
                out.push_str(&placeholder(i + by));
                len
            }
            None => {
                out.push(c);
                c.len_utf8()
            }
        };
        rest = &rest[len..];
    }
    out
}

/// Where `range` of a doc comment is in the source.
fn span_of(map: &[DocSpan], range: &Range<usize>) -> Option<Span> {
    let start = u32::try_from(range.start).ok()?;
    let end = u32::try_from(range.end).ok()?;
    let at = |s: &DocSpan| s.text[0] <= start && start < s.text[1];
    let span = map.iter().find(|s| at(s))?;
    if span.text[1] - span.text[0] != span.source[1] - span.source[0] {
        return Some(Span::new(span.source[0], span.source[1]));
    }
    let from = span.source[0] + (start - span.text[0]);
    Some(Span::new(from, (from + (end - start)).min(span.source[1])))
}

/// `map` after `range` of its text gave way to `len` other bytes.
fn shifted(map: &[DocSpan], range: &Range<usize>, len: usize) -> Vec<DocSpan> {
    let (Ok(start), Ok(end), Ok(len)) = (
        u32::try_from(range.start),
        u32::try_from(range.end),
        u32::try_from(len),
    ) else {
        return Vec::new();
    };
    let after = |at: u32| at - end + start + len;
    let mut out = Vec::new();
    for span in map {
        let [from, to] = span.text;
        if to <= start {
            out.push(*span);
        } else if from >= end {
            out.push(DocSpan {
                text: [after(from), after(to)],
                source: span.source,
            });
        } else if to - from == span.source[1] - span.source[0] {
            if from < start {
                out.push(DocSpan {
                    text: [from, start],
                    source: [span.source[0], span.source[0] + (start - from)],
                });
            }
            if to > end {
                out.push(DocSpan {
                    text: [after(end), after(to)],
                    source: [span.source[1] - (to - end), span.source[1]],
                });
            }
        }
    }
    out
}
