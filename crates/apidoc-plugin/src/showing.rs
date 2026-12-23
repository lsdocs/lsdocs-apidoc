//! What a placement shows, and which of an item's showings links go to.
//! `generate` decides both, and `place` shows the same.

use std::collections::{BTreeMap, BTreeSet};

use lsdocs_apidoc::Item;
use lsdocs_plugin_sdk::doctree::{Custom, Node};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::domain::{self, AutoMiss};
use crate::{Placement, State, Vocabulary};

/// An item: its domain and path.
pub(crate) type Key = (String, Vec<String>);

/// Something known of each item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "Vec<(Key, V)>", into = "Vec<(Key, V)>")]
#[serde(bound(serialize = "V: Clone + Serialize"))]
pub(crate) struct ByItem<V>(pub BTreeMap<Key, V>);

impl<V> Default for ByItem<V> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

impl<V> From<Vec<(Key, V)>> for ByItem<V> {
    fn from(pairs: Vec<(Key, V)>) -> Self {
        Self(pairs.into_iter().collect())
    }
}

impl<V> From<ByItem<V>> for Vec<(Key, V)> {
    fn from(map: ByItem<V>) -> Self {
        map.0.into_iter().collect()
    }
}

/// The members each item's own doc comment places: its list of members
/// leaves them out.
pub(crate) type LaidOut = ByItem<Vec<Vec<String>>>;

/// The showing of an item links go to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Owner {
    /// The page it is on.
    pub page: String,
    /// Whether a group on the page placed it, or an item it is in the doc
    /// comment of: those rank after the ones placed by name.
    pub grouped: bool,
    /// Whether an `auto-group` placed it, anywhere: naming the item once
    /// more is then no mistake.
    pub by_group: bool,
}

pub(crate) type Owners = ByItem<Owner>;

/// The members an auto directive shows with `item`: all but modules,
/// which have their own directive, and those its doc comment places.
pub(crate) fn listed<'i>(
    item: &'i Item,
    domain: &str,
    laid_out: &LaidOut,
) -> impl Iterator<Item = &'i Item> {
    let out: BTreeSet<Vec<String>> = laid_out
        .0
        .get(&(domain.to_owned(), item.path.clone()))
        .map(|paths| paths.iter().cloned().collect())
        .unwrap_or_default();
    item.members
        .iter()
        .filter(move |m| !m.kind.is_module() && !out.contains(&m.path))
}

/// The items an auto directive of `item` shows itself: the item, and if
/// `members`, those it lists and theirs.
pub(crate) fn placed_items<'i>(
    item: &'i Item,
    domain: &str,
    members: bool,
    laid_out: &LaidOut,
) -> Vec<&'i Item> {
    let mut out = vec![item];
    if members {
        for member in listed(item, domain, laid_out) {
            out.extend(placed_items(member, domain, true, laid_out));
        }
    }
    out
}

/// The items `placement` places, each as its own auto directive would.
pub(crate) fn resolve<'s>(
    state: &'s State,
    vocabulary: &Vocabulary,
    placement: &Placement,
) -> Result<Vec<&'s Item>, AutoMiss> {
    let domain = placement.domain.as_str();
    if !placement.group {
        return domain::find_auto(
            state,
            vocabulary,
            domain,
            &placement.name,
            &placement.scope,
            &placement.construct,
        )
        .map(|item| vec![item]);
    }
    let paths = state.groups.0.paths(domain, &placement.name);
    if paths.is_empty() {
        return Err(AutoMiss::EmptyGroup);
    }
    // The last item of a path, as `State::item` finds it.
    let by_path: BTreeMap<&[String], &Item> = match &placement.within {
        // In a doc comment: the members of its item.
        Some(within) => state
            .item(domain, within)
            .into_iter()
            .flat_map(|i| &i.members)
            .map(|m| state.named(domain, m))
            .map(|m| (m.path.as_slice(), m))
            .collect(),
        None => state
            .items_of(domain)
            .map(|i| (i.path.as_slice(), i))
            .collect(),
    };
    let items: Vec<&Item> = paths
        .iter()
        .filter_map(|p| by_path.get(p.as_slice()).copied())
        .collect();
    // An item another one of them shows is not placed again.
    let inside: BTreeSet<&[String]> = if placement.members {
        let whole = LaidOut::default();
        items
            .iter()
            .flat_map(|i| placed_items(i, domain, true, &whole).into_iter().skip(1))
            .map(|i| i.path.as_slice())
            .collect()
    } else {
        BTreeSet::new()
    };
    let items: Vec<&Item> = items
        .into_iter()
        .filter(|i| !inside.contains(i.path.as_slice()))
        .collect();
    if items.is_empty() {
        return Err(AutoMiss::EmptyGroup);
    }
    Ok(items)
}

/// Marks `node`, a placed item, for as long as its page is being put
/// together: whether links go to this showing, and whether a group placed
/// it (see [`Owner::grouped`]).
pub(crate) fn mark(node: &mut Node, target: bool, grouped: bool) {
    if let Node::Custom(c) = node {
        c.attrs.insert(TARGET.to_owned(), json!(target));
        c.attrs.insert(GROUPED.to_owned(), json!(grouped));
    }
}

const TARGET: &str = "target";
const GROUPED: &str = "grouped";

/// The placed item `custom` is, and whether a group placed it; `None` for
/// anything else, an item described by hand included.
pub(crate) fn placed(custom: &Custom) -> Option<(Key, bool)> {
    if custom.kind != "api-item" || !custom.attrs.contains_key(TARGET) {
        return None;
    }
    let grouped = custom.attrs.get(GROUPED).and_then(Value::as_bool);
    let domain = custom.attrs.get("domain").and_then(Value::as_str)?;
    let path = serde_json::from_value(custom.attrs.get("scope")?.clone()).ok()?;
    Some(((domain.to_owned(), path), grouped.unwrap_or(false)))
}

/// Settles a page's placed items: links go to the first showing marked for
/// it, and the others lose their ids (their own, not those of the items
/// placed in them). The marks go.
pub(crate) fn settle(nodes: &mut Vec<Node>) {
    settle_in(nodes, false, &mut BTreeSet::new());
}

fn settle_in(nodes: &mut Vec<Node>, strip: bool, seen: &mut BTreeSet<Key>) {
    if strip {
        nodes.retain(|n| !matches!(n, Node::ObjectTarget(_) | Node::Anchor(_)));
    }
    for node in nodes {
        let mut strip = strip;
        match node {
            Node::Custom(custom) => {
                if let Some((key, _)) = placed(custom) {
                    let target = custom.attrs.remove(TARGET) == Some(Value::Bool(true));
                    custom.attrs.remove(GROUPED);
                    strip = !(target && seen.insert(key));
                }
            }
            Node::Section(n) if strip => n.id = None,
            Node::Heading(n) if strip => n.id = None,
            Node::Figure(n) if strip => n.id = None,
            _ => {}
        }
        if let Some(children) = node.children_mut() {
            settle_in(children, strip, seen);
        }
    }
}
