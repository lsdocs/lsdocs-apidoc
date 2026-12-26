//! Which items are in which group: by the tags in their doc comments, and
//! for items without one, by the patterns of the `groups` setting. And what
//! the sources say of a group itself.

use std::collections::{BTreeMap, BTreeSet};

use lsdocs_apidoc::{DocSpan, Item, ItemKind, Location, RecordedNode};
use lsdocs_plugin_sdk::protocol::Diagnostic;
use serde::{Deserialize, Serialize};

use crate::anchors::{AnchorKey, Anchors};
use crate::names::Names;
use crate::{Family, ItemPattern, Language, Options, article, warning};

/// What a doc comment says of a group itself (`\defgroup io Input and
/// output`): `auto-group` shows it before the items. A group described in
/// several places has the title and the text of the first that gives each, by
/// the files' paths and then their lines; in a doc comment, one of the same
/// file comes before them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GroupDocs {
    /// The group's name.
    pub name: String,
    /// The domain whose group it is; `None` for each of the family.
    pub domain: Option<String>,
    /// Its title: plain text.
    pub title: Option<String>,
    /// Its text, read like an item's doc comment.
    pub docs: Option<String>,
    /// As [`Item::docs_map`].
    pub docs_map: Vec<DocSpan>,
    /// As [`Item::docs_nodes`].
    pub docs_nodes: Vec<RecordedNode>,
    /// The scope names in the text are looked up in: a module's path.
    pub scope: Vec<String>,
    /// Where it is.
    pub location: Option<Location>,
}

impl GroupDocs {
    /// An item with its text as the doc comment.
    pub(crate) fn item(&self, domain: &str) -> Item {
        let mut item = Item::new(ItemKind::Module, self.scope.clone());
        item.domain = Some(domain.to_owned());
        item.docs.clone_from(&self.docs);
        item.docs_map.clone_from(&self.docs_map);
        item.docs_nodes.clone_from(&self.docs_nodes);
        item.location.clone_from(&self.location);
        item
    }

    /// Its file and line, which order the descriptions of a group.
    fn place(&self) -> Option<(String, Option<u32>)> {
        let location = self.location.as_ref()?;
        Some((plain(&location.file), location.line))
    }
}

/// The path `file`, as each way to write it: `a/b` for `./a\\b`.
fn plain(file: &str) -> String {
    let file = file.replace('\\', "/");
    let mut parts: Vec<&str> = Vec::new();
    for (i, part) in file.split('/').enumerate() {
        if part != "." && (i == 0 || !part.is_empty()) {
            parts.push(part);
        }
    }
    parts.join("/")
}

/// The text of a group.
#[derive(Debug)]
pub(crate) struct GroupText {
    /// What tells it from other texts, those of the same group too, and
    /// from the items, whose anchors start with their domain and a dot.
    pub anchor: String,
    /// An item whose doc comment it is.
    pub item: Item,
}

impl GroupText {
    /// Its key among those of the items: it is of no domain, as several may
    /// show it.
    pub fn key(&self) -> AnchorKey {
        (String::new(), self.anchor.clone())
    }
}

/// What the anchor of a text starts with, before its place among them.
const TEXT: &str = "group-text:";

/// What is shown of a group itself.
#[derive(Debug, Default)]
pub(crate) struct Description {
    pub title: Option<String>,
    pub text: Option<GroupText>,
}

/// The groups of each domain.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Groups {
    /// By domain, then by name, the anchors of their items in the order they
    /// were extracted. (Two items may share a path.)
    items: BTreeMap<String, BTreeMap<String, Vec<String>>>,
    /// What describes them, in the order it counts.
    described: Vec<GroupDocs>,
}

impl Groups {
    /// Adds what describes the groups.
    pub fn describe(&mut self, described: &[GroupDocs]) {
        self.described = described.to_vec();
        self.described.sort_by_cached_key(GroupDocs::place);
    }

    /// The file of the text whose anchor is `anchor`.
    pub fn file_of(&self, anchor: &str) -> Option<&str> {
        let at: usize = anchor.strip_prefix(TEXT)?.parse().ok()?;
        let location = self.described.get(at)?.location.as_ref()?;
        Some(&location.file)
    }

    /// What describes `domain`'s group `name`, for a directive in `file` if
    /// that is a source file.
    pub fn description(&self, domain: &str, name: &str, file: Option<&str>) -> Description {
        let of_group = |(_, docs): &(usize, &GroupDocs)| {
            docs.name == name && docs.domain.as_deref().is_none_or(|d| d == domain)
        };
        let all = self.described.iter().enumerate();
        let mut found: Vec<(usize, &GroupDocs)> = all.filter(of_group).collect();
        let file = file.map(plain);
        found.sort_by_key(|(_, docs)| file.is_none() || docs.place().map(|(f, _)| f) != file);
        let says = |text: &&str| !text.trim().is_empty();
        let title = found
            .iter()
            .find_map(|(_, d)| d.title.as_deref().filter(says));
        let text = found
            .iter()
            .find(|(_, d)| d.docs.as_deref().filter(says).is_some());
        Description {
            title: title.map(|t| t.trim().to_owned()),
            text: text.map(|(at, docs)| GroupText {
                anchor: format!("{TEXT}{at}"),
                item: docs.item(domain),
            }),
        }
    }

    /// The anchors of `domain`'s items in the group `name`.
    pub fn anchors(&self, domain: &str, name: &str) -> &[String] {
        self.items
            .get(domain)
            .and_then(|groups| groups.get(name))
            .map_or(&[], Vec::as_slice)
    }

    /// The groups of each of `domain`'s items, by its anchor.
    pub fn by_anchor(&self, domain: &str) -> BTreeMap<&str, Vec<&str>> {
        let mut out: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (name, anchors) in self.items.get(domain).into_iter().flatten() {
            for anchor in anchors {
                out.entry(anchor).or_default().push(name);
            }
        }
        out
    }

    fn add(&mut self, domain: &str, name: &str, anchor: &str) {
        self.items
            .entry(domain.to_owned())
            .or_default()
            .entry(name.to_owned())
            .or_default()
            .push(anchor.to_owned());
    }
}

/// A pattern of the `groups` setting.
struct GroupPattern {
    group: String,
    text: String,
    /// Read for each domain, with its separator, in the family's order.
    by_domain: Vec<(String, ItemPattern)>,
}

/// The patterns of the `groups` setting.
pub(crate) struct Patterns(Vec<GroupPattern>);

impl Patterns {
    /// Reads the `groups` setting of `options`. A pattern that cannot be
    /// read is an error naming its group.
    pub fn read<F: Family>(family: &F, options: &Options) -> Result<Self, String> {
        let mut out = Vec::new();
        for (group, patterns) in &options.groups {
            for text in patterns {
                let by_domain = family
                    .languages()
                    .iter()
                    .map(|l| {
                        let pattern = crate::read_pattern(l, text)
                            .map_err(|e| format!("groups: `{group}`: {e}"))?;
                        Ok((l.domain().to_owned(), pattern))
                    })
                    .collect::<Result<_, String>>()?;
                out.push(GroupPattern {
                    group: group.trim().to_owned(),
                    text: text.clone(),
                    by_domain,
                });
            }
        }
        Ok(Self(out))
    }
}

/// The groups of `items`, whose tags `tags` reads. Warns of a tag on an
/// item no directive places, and of a pattern no item fits.
pub(crate) fn resolve<F: Family>(
    family: &F,
    patterns: &Patterns,
    items: &[Item],
    names: &Names,
    anchors: &Anchors,
    tags: impl Fn(&str, &Item) -> Vec<String>,
) -> (Groups, Vec<Diagnostic>) {
    let mut groups = Groups::default();
    let mut diagnostics = Vec::new();
    let mut matched = vec![false; patterns.0.len()];
    for language in family.languages() {
        let domain = language.domain();
        let vocabulary = language.vocabulary();
        // Each anchor once, where it is first; its item is the last one, as
        // a directive naming it finds, with the tags of all of them.
        let mut order: Vec<(&Item, Vec<String>)> = Vec::new();
        let mut at: BTreeMap<String, usize> = BTreeMap::new();
        for item in items
            .iter()
            .filter(|top| top.domain.as_deref() == Some(domain))
            .flat_map(Item::walk)
            .filter(|item| names.stands_for(domain, &item.path).is_none())
        {
            let anchor = anchors.of(domain, item);
            match at.get(&anchor) {
                Some(&i) => {
                    let (last, tagged) = &mut order[i];
                    *last = item;
                    for tag in tags(domain, item) {
                        if !tagged.contains(&tag) {
                            tagged.push(tag);
                        }
                    }
                }
                None => {
                    at.insert(anchor, order.len());
                    order.push((item, tags(domain, item)));
                }
            }
        }
        for (item, tagged) in order {
            // A header is in none: a pattern for functions could match it.
            if !vocabulary.placeable(item) || vocabulary.is_page(item) {
                if !tagged.is_empty() {
                    let what = item
                        .construct
                        .clone()
                        .unwrap_or_else(|| item.kind.label().to_owned());
                    diagnostics.push(warning(
                        None,
                        format!(
                            "`{}`: {} {what} is not placed by a group ({})",
                            item.qualified(language.separator()),
                            article(&what),
                            tagged
                                .iter()
                                .map(|t| format!("`{t}`"))
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                    ));
                }
                continue;
            }
            let mut fitting = BTreeSet::new();
            let others = names.of(domain, &item.path);
            for (i, pattern) in patterns.0.iter().enumerate() {
                let mut by_domain = pattern.by_domain.iter();
                let fits = by_domain.any(|(d, p)| d == domain && p.fits(item, &others));
                if fits {
                    matched[i] = true;
                    fitting.insert(pattern.group.as_str());
                }
            }
            let anchor = anchors.of(domain, item);
            if tagged.is_empty() {
                for group in fitting {
                    groups.add(domain, group, &anchor);
                }
            } else {
                for group in &tagged {
                    groups.add(domain, group, &anchor);
                }
            }
        }
    }
    for (pattern, _) in patterns.0.iter().zip(matched).filter(|(_, m)| !m) {
        diagnostics.push(warning(
            None,
            format!(
                "groups: `{}`: no item matches `{}`",
                pattern.group, pattern.text
            ),
        ));
    }
    (groups, diagnostics)
}
