//! What a placement shows, and which of an item's showings links go to.
//! `generate` decides both, and `place` shows the same.

use std::collections::{BTreeMap, BTreeSet};

use lsdocs_apidoc::{DocStyle, Item};
use lsdocs_plugin_sdk::doctree::{Custom, Node, plain_text};
use lsdocs_plugin_sdk::protocol::Diagnostic;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::anchors::{AnchorKey, Anchors};
use crate::domain::{self, AutoMiss};
use crate::groups::Description;
use crate::items::Items;
use crate::names::Names;
use crate::parts::{TOC, is_empty_body};
use crate::{Language, Placement, State, Vocabulary};

/// An item: its domain and path.
pub(crate) type Key = (String, Vec<String>);

/// Something known by a key, written as a list of pairs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "Vec<(K, V)>", into = "Vec<(K, V)>")]
#[serde(bound(
    serialize = "K: Clone + Serialize, V: Clone + Serialize",
    deserialize = "K: Ord + Deserialize<'de>, V: Deserialize<'de>"
))]
pub(crate) struct ByKey<K, V>(pub BTreeMap<K, V>);

/// Something known of each path.
pub(crate) type ByItem<V> = ByKey<Key, V>;

impl<K, V> Default for ByKey<K, V> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

impl<K: Ord, V> From<Vec<(K, V)>> for ByKey<K, V> {
    fn from(pairs: Vec<(K, V)>) -> Self {
        Self(pairs.into_iter().collect())
    }
}

impl<K, V> From<ByKey<K, V>> for Vec<(K, V)> {
    fn from(map: ByKey<K, V>) -> Self {
        map.0.into_iter().collect()
    }
}

/// The members each item's own doc comment places: its list of members
/// leaves them out. For each preset the comment is read with, since what
/// is a directive in one markup is text in another. The members by their
/// anchors.
pub(crate) type LaidOut = ByKey<AnchorKey, Vec<(Option<DocStyle>, Vec<String>)>>;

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
    /// Whether that page is generated: placing the item on another too is
    /// no mistake.
    pub generated: bool,
}

pub(crate) type Owners = ByKey<AnchorKey, Owner>;

/// What it takes to tell which items an auto directive shows.
#[derive(Clone, Copy)]
pub(crate) struct Listing<'s, 'l> {
    pub items: &'s Items,
    pub names: &'s Names,
    pub anchors: &'s Anchors,
    pub laid_out: &'l LaidOut,
    /// The preset the doc comments are read with.
    pub preset: Option<DocStyle>,
    /// The re-exports whose items are shown in their place.
    pub in_place: &'l ByItem<()>,
}

impl<'s> Listing<'s, '_> {
    /// The members shown with `item`: all but modules, which have their own
    /// directive, and those its doc comment places. A re-export shown in
    /// place is the items it stands for.
    pub fn listed(self, item: &'s Item, domain: &str) -> Vec<&'s Item> {
        let key = |path: &[String]| (domain.to_owned(), path.to_vec());
        let out: BTreeSet<&str> = self
            .laid_out
            .0
            .get(&self.anchors.key(domain, item))
            .into_iter()
            .flatten()
            .filter(|(preset, _)| *preset == self.preset)
            .flat_map(|(_, members)| members)
            .map(String::as_str)
            .collect();
        let mut listed = Vec::new();
        for member in &item.members {
            if out.contains(self.anchors.of(domain, member).as_str()) {
                continue;
            }
            match self.names.stands_for(domain, &member.path) {
                Some(of) if self.in_place.0.contains_key(&key(&member.path)) => {
                    listed.extend(self.items.at(domain, of));
                }
                _ => listed.push(member),
            }
        }
        listed.retain(|m| !m.kind.is_module());
        listed
    }

    /// The items an auto directive of `item` shows itself: the item, and
    /// if `members`, those it lists and theirs.
    pub fn placed_items(self, item: &'s Item, domain: &str, members: bool) -> Vec<&'s Item> {
        let mut out = vec![item];
        if members {
            for member in self.listed(item, domain) {
                out.extend(self.placed_items(member, domain, true));
            }
        }
        out
    }
}

/// The item whose doc comment `placement` is in.
fn enclosing<'s>(state: &'s State, placement: &Placement) -> Option<&'s Item> {
    let domain = placement.domain.as_str();
    let within = placement.within.as_ref()?;
    let mut items = state.items.0.at(domain, within);
    let is_it = |i: &&Item| Some(state.anchors.0.of(domain, i)) == placement.within_anchor;
    items.find(is_it).or_else(|| state.item(domain, within))
}

/// What describes the group `placement` places.
pub(crate) fn description(state: &State, placement: &Placement) -> Description {
    let groups = &state.groups.0;
    let file = match &placement.within_text {
        Some(text) => groups.file_of(text),
        None => enclosing(state, placement).and_then(Item::file_of_docs),
    };
    groups.description(&placement.domain, &placement.name, file)
}

/// The items `placement` places, each as its own auto directive would.
pub(crate) fn resolve<'s>(
    language: &impl Language,
    state: &'s State,
    vocabulary: &Vocabulary,
    placement: &Placement,
) -> Result<Vec<&'s Item>, AutoMiss> {
    let domain = placement.domain.as_str();
    if !placement.group {
        return domain::find_auto(
            language,
            state,
            vocabulary,
            &placement.name,
            &placement.scope,
            &placement.construct,
        )
        .map(|item| vec![item]);
    }
    let members = state.groups.0.anchors(domain, &placement.name);
    if members.is_empty() {
        return Err(AutoMiss::EmptyGroup);
    }
    let anchor = |item: &Item| state.anchors.0.of(domain, item);
    // The last item of an anchor, as `State::item` finds it.
    let by_anchor: BTreeMap<String, &Item> = match &placement.within {
        // In a doc comment: the members of its item.
        Some(_) => enclosing(state, placement)
            .into_iter()
            .flat_map(|i| &i.members)
            .flat_map(|m| state.named(domain, m))
            .map(|m| (anchor(m), m))
            .collect(),
        None => state.items_of(domain).map(|i| (anchor(i), i)).collect(),
    };
    let items: Vec<&Item> = members
        .iter()
        .filter_map(|member| by_anchor.get(member).copied())
        .collect();
    // An item another one of them shows is not placed again.
    let inside: BTreeSet<String> = if placement.has_members() {
        let whole = LaidOut::default();
        let listing = Listing {
            laid_out: &whole,
            ..state.listing(placement.preset.0)
        };
        items
            .iter()
            .flat_map(|i| listing.placed_items(i, domain, true).into_iter().skip(1))
            .map(anchor)
            .collect()
    } else {
        BTreeSet::new()
    };
    let items: Vec<&Item> = items
        .into_iter()
        .filter(|i| !inside.contains(&anchor(i)))
        .collect();
    if items.is_empty() {
        return Err(AutoMiss::EmptyGroup);
    }
    Ok(items)
}

/// Marks `node`, a placed item, for as long as its page is being put
/// together: its anchor if links go to this showing, whether a group placed it
/// (see [`Owner::grouped`]), and where its doc comment is.
pub(crate) fn mark(node: &mut Node, target: Option<&str>, grouped: bool, written: &Written) {
    if let Node::Custom(c) = node {
        c.attrs.insert(TARGET.to_owned(), json!(target));
        c.attrs.insert(GROUPED.to_owned(), json!(grouped));
        c.attrs.insert(WRITTEN.to_owned(), json!(written));
    }
}

const TARGET: &str = "target";
const GROUPED: &str = "grouped";
const WRITTEN: &str = "written";

/// Where the doc comment of a shown item is written.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Written {
    /// The item's anchor.
    pub anchor: String,
    /// Its file, if known.
    pub file: Option<String>,
    /// Whether another page reports the problems in it: the one links to
    /// the item go to.
    pub elsewhere: bool,
    /// The dialect preset it is read with, which what it places takes on.
    pub preset: Option<DocStyle>,
}

impl Written {
    /// `diagnostic`, about a node of the doc comment: in its file if it has
    /// a span, which is in that file, and then only on one page.
    pub fn locate(&self, mut diagnostic: Diagnostic) -> Option<Diagnostic> {
        if diagnostic.span.is_some() {
            if self.elsewhere {
                return None;
            }
            diagnostic.source.clone_from(&self.file);
        }
        Some(diagnostic)
    }
}

/// An item shown on a page.
#[derive(Debug, Clone)]
pub(crate) struct Placed {
    pub key: Key,
    /// Whether a group placed it.
    pub grouped: bool,
    pub written: Written,
    /// Whether it is no item, but the text of a group.
    pub is_group: bool,
}

impl Placed {
    /// What tells its item, or the text, from others.
    pub fn anchor_key(&self) -> AnchorKey {
        let domain = match self.is_group {
            true => String::new(),
            false => self.key.0.clone(),
        };
        (domain, self.written.anchor.clone())
    }
}

/// The placed item or group's text `custom` is; `None` for anything else, an
/// item described by hand included.
pub(crate) fn placed(custom: &Custom) -> Option<Placed> {
    let is_group = is_group_text(custom);
    if !is_group && (custom.kind != "api-item" || !custom.attrs.contains_key(TARGET)) {
        return None;
    }
    let grouped = custom.attrs.get(GROUPED).and_then(Value::as_bool);
    let domain = custom.attrs.get("domain").and_then(Value::as_str)?;
    let path = serde_json::from_value(custom.attrs.get("scope")?.clone()).ok()?;
    let written = custom.attrs.get(WRITTEN).cloned();
    Some(Placed {
        key: (domain.to_owned(), path),
        grouped: grouped.unwrap_or(false),
        written: written
            .and_then(|w| serde_json::from_value(w).ok())
            .unwrap_or_default(),
        is_group,
    })
}

const GROUP_TEXT: &str = "api-group-text";

/// The text of a group of `domain`, `nodes`, for as long as its page is
/// being put together: a doc comment in `scope`.
pub(crate) fn group_text(
    domain: &str,
    scope: &[String],
    nodes: Vec<Node>,
    grouped: bool,
    written: &Written,
) -> Node {
    Node::Custom(Custom {
        span: None,
        kind: GROUP_TEXT.to_owned(),
        attrs: [
            ("domain".to_owned(), json!(domain)),
            ("scope".to_owned(), json!(scope)),
            (GROUPED.to_owned(), json!(grouped)),
            (WRITTEN.to_owned(), json!(written)),
        ]
        .into(),
        children: nodes,
    })
}

/// Whether `custom` is a [`group_text`].
pub(crate) fn is_group_text(custom: &Custom) -> bool {
    custom.kind == GROUP_TEXT
}

const OVERLOAD: &str = "api-overload";

/// The documentation of one overload, `nodes`, for as long as its page is
/// being put together: a doc comment of its own, with its own place.
pub(crate) fn overload(nodes: Vec<Node>, written: &Written) -> Node {
    Node::Custom(Custom {
        span: None,
        kind: OVERLOAD.to_owned(),
        attrs: [(WRITTEN.to_owned(), json!(written))].into(),
        children: nodes,
    })
}

/// Where the doc comment is that `custom`, an [`overload`], holds.
pub(crate) fn written_of_overload(custom: &Custom) -> Option<Written> {
    let written = custom
        .attrs
        .get(WRITTEN)
        .filter(|_| custom.kind == OVERLOAD)?;
    serde_json::from_value(written.clone()).ok()
}

/// Puts what those of `nodes` that are of `kind` hold in their place.
fn unwrap(nodes: &mut Vec<Node>, kind: &str) {
    let is_of_kind = |n: &Node| matches!(n, Node::Custom(c) if c.kind == kind);
    if !nodes.iter().any(is_of_kind) {
        return;
    }
    for node in std::mem::take(nodes) {
        match node {
            Node::Custom(c) if c.kind == kind => nodes.extend(c.children),
            node => nodes.push(node),
        }
    }
}

/// Settles a page's placed items: links go to the first showing marked for
/// it, and the others lose their ids (their own, not those of the items
/// placed in them). So do the labels in a copy of a doc comment. The marks
/// go.
pub(crate) fn settle(nodes: &mut Vec<Node>) {
    settle_in(nodes, false, false, &mut Seen::default());
}

/// What a page has shown.
#[derive(Default)]
struct Seen {
    /// Items, by their anchors.
    items: BTreeSet<String>,
    /// Sections in doc comments, by id and title.
    sections: BTreeSet<(String, String)>,
    /// Labels in doc comments, by id and title.
    labels: BTreeSet<(String, String)>,
}

/// `inside` is whether `nodes` are in a placed item, and `strip` whether
/// that lost its ids.
fn settle_in(nodes: &mut Vec<Node>, inside: bool, strip: bool, seen: &mut Seen) {
    unwrap(nodes, OVERLOAD);
    nodes.retain(|n| match n {
        Node::ObjectTarget(_) | Node::Anchor(_) if strip => false,
        Node::ObjectTarget(t) if inside && t.domain == "std" => {
            let title = t.display.clone().unwrap_or_default();
            seen.labels.insert((t.id.clone(), title))
        }
        _ => true,
    });
    for node in nodes.iter_mut() {
        let (mut inside, mut strip) = (inside, strip);
        match node {
            Node::Custom(custom) => {
                if let Some(placed) = placed(custom).filter(|p| p.is_group) {
                    let Written {
                        anchor, elsewhere, ..
                    } = placed.written;
                    // Not as the item it is in: that may be shown again.
                    strip = elsewhere || !seen.items.insert(anchor);
                    inside = true;
                } else if placed(custom).is_some() {
                    let target = match custom.attrs.remove(TARGET) {
                        Some(Value::String(anchor)) => Some(anchor),
                        _ => None,
                    };
                    custom.attrs.remove(GROUPED);
                    custom.attrs.remove(WRITTEN);
                    strip = !target.is_some_and(|anchor| seen.items.insert(anchor));
                    inside = true;
                }
                // Without its anchor, there is nothing to list.
                if strip && custom.kind == "api-item" {
                    custom.attrs.remove(TOC);
                }
            }
            Node::Section(n) if strip => n.id = None,
            Node::Section(n) if inside => {
                let title = match n.children.first() {
                    Some(Node::Heading(h)) => plain_text(&h.children),
                    _ => String::new(),
                };
                n.id =
                    n.id.take()
                        .filter(|id| seen.sections.insert((id.clone(), title)));
            }
            Node::Heading(n) if strip => n.id = None,
            Node::Figure(n) if strip => n.id = None,
            _ => {}
        }
        if let Some(children) = node.children_mut() {
            settle_in(children, inside, strip, seen);
        }
    }
    unwrap(nodes, GROUP_TEXT);
    nodes.retain(|n| !is_empty_body(n));
}
