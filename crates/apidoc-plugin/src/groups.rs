//! Which items are in which group: by the tags in their doc comments, and
//! for items without one, by the patterns of the `groups` setting.

use std::collections::{BTreeMap, BTreeSet};

use lsdocs_apidoc::Item;
use lsdocs_plugin_sdk::protocol::Diagnostic;
use serde::{Deserialize, Serialize};

use crate::anchors::Anchors;
use crate::names::Names;
use crate::{Family, ItemPattern, Language, Options, article, warning};

/// The groups of each domain: by domain, then by name, the anchors of their
/// items in the order they were extracted. (Two items may share a path.)
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Groups(BTreeMap<String, BTreeMap<String, Vec<String>>>);

impl Groups {
    /// The anchors of `domain`'s items in the group `name`.
    pub fn anchors(&self, domain: &str, name: &str) -> &[String] {
        self.0
            .get(domain)
            .and_then(|groups| groups.get(name))
            .map_or(&[], Vec::as_slice)
    }

    /// The groups of each of `domain`'s items, by its anchor.
    pub fn by_anchor(&self, domain: &str) -> BTreeMap<&str, Vec<&str>> {
        let mut out: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (name, anchors) in self.0.get(domain).into_iter().flatten() {
            for anchor in anchors {
                out.entry(anchor).or_default().push(name);
            }
        }
        out
    }

    fn add(&mut self, domain: &str, name: &str, anchor: &str) {
        self.0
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
