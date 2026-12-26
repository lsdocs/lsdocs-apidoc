//! What a template sees of the project: its items and pages.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use lsdocs_apidoc::{Item, Visibility};
use minijinja::value::{Enumerator, Object, Value};

use crate::anchors::AnchorKey;
use crate::pages::layout::{Page, PageKind};
use crate::prepare::Prepared;
use crate::{Family, Language, names};

/// The items and pages, each found by its position.
#[derive(Debug, Default)]
pub(crate) struct Model {
    pub items: Vec<ItemData>,
    pub pages: Vec<PageData>,
}

#[derive(Debug)]
pub(crate) struct ItemData {
    pub name: String,
    pub qualified: String,
    pub construct: String,
    /// The auto directive that places it, if there is one; for a re-export,
    /// that of the item it is a name of.
    pub directive: Option<String>,
    /// The name the directive takes.
    pub placed: String,
    pub is_reexport: bool,
    groups: Vec<String>,
    private: bool,
    is_module: bool,
    members: Vec<usize>,
    /// Its page; that of the item, for a re-export that is a name of one,
    /// or of the module showing that.
    page: Option<usize>,
}

#[derive(Debug)]
pub(crate) struct PageData {
    /// Its source path.
    pub source: String,
    pub title: String,
    pub domain: Option<String>,
    is_module: bool,
    pub item: Option<usize>,
    /// The items directly in it.
    pub members: Vec<usize>,
    pub below: Vec<usize>,
}

impl Model {
    /// The model of `pages`, whose source paths are `sources`.
    pub fn new<F: Family>(
        family: &F,
        pages: &[Page<'_>],
        sources: &[String],
        prepared: &Prepared,
    ) -> Self {
        let mut own: HashMap<AnchorKey, usize> = HashMap::new();
        for (at, page) in pages.iter().enumerate() {
            if let (Some(domain), Some(item)) = (&page.domain, page.item) {
                own.insert(prepared.anchors.key(domain, item), at);
            }
        }
        let mut items = Vec::new();
        let mut known: HashMap<AnchorKey, usize> = HashMap::new();
        let mut tops: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for language in family.languages() {
            let domain = language.domain();
            let of_domain = || {
                let tops = prepared.items.tops().iter();
                tops.filter(|top| top.domain.as_deref() == Some(domain))
            };
            let mut shown = HashMap::new();
            let mut by_path = HashMap::new();
            for item in of_domain().flat_map(|top| top.walk()) {
                by_path.entry(item.path.as_slice()).or_insert(item);
            }
            for top in of_domain() {
                find_shown(domain, prepared, &own, top, None, &mut shown);
            }
            let mut reader = Reader {
                language,
                vocabulary: language.vocabulary(),
                prepared,
                own: &own,
                shown,
                by_path,
                groups: prepared.groups.by_anchor(domain),
                items: &mut items,
                known: &mut known,
            };
            let of_domain: Vec<usize> = of_domain().map(|top| reader.add(top)).collect();
            tops.insert(domain, of_domain);
        }
        let pages = pages
            .iter()
            .zip(sources)
            .map(|(page, source)| {
                let item = page
                    .domain
                    .as_ref()
                    .zip(page.item)
                    .and_then(|(domain, item)| known.get(&prepared.anchors.key(domain, item)))
                    .copied();
                let members = match (item, &page.domain) {
                    (Some(item), _) => items[item].members.clone(),
                    (None, Some(domain)) => tops.get(domain.as_str()).cloned().unwrap_or_default(),
                    (None, None) => tops.values().flatten().copied().collect(),
                };
                PageData {
                    source: source.clone(),
                    title: page.title.clone(),
                    domain: page.domain.clone(),
                    is_module: page.kind == PageKind::Module,
                    item,
                    members,
                    below: page.below.clone(),
                }
            })
            .collect();
        Self { items, pages }
    }
}

/// Finds the page that shows each item in `item`: its own, or that of what
/// it is in (`page`).
fn find_shown<'i>(
    domain: &str,
    prepared: &Prepared,
    own: &HashMap<AnchorKey, usize>,
    item: &'i Item,
    page: Option<usize>,
    shown: &mut HashMap<&'i [String], usize>,
) {
    let page = own
        .get(&prepared.anchors.key(domain, item))
        .copied()
        .or_else(|| page.filter(|_| !item.kind.is_module()));
    if let Some(page) = page {
        shown.entry(&item.path).or_insert(page);
    }
    for member in &item.members {
        find_shown(domain, prepared, own, member, page, shown);
    }
}

/// Reads the items of a domain into a [`Model`].
struct Reader<'r, L> {
    language: &'r L,
    vocabulary: crate::Vocabulary,
    prepared: &'r Prepared,
    own: &'r HashMap<AnchorKey, usize>,
    shown: HashMap<&'r [String], usize>,
    by_path: HashMap<&'r [String], &'r Item>,
    /// The groups of each item, by its anchor.
    groups: BTreeMap<&'r str, Vec<&'r str>>,
    items: &'r mut Vec<ItemData>,
    known: &'r mut HashMap<AnchorKey, usize>,
}

impl<L: Language> Reader<'_, L> {
    /// Adds `item` and its members. Overloads are one item.
    fn add(&mut self, item: &Item) -> usize {
        let domain = self.language.domain();
        let key = self.prepared.anchors.key(domain, item);
        let own = self.own.get(&key).copied();
        let page = own.or_else(|| {
            let of = self.prepared.names.stands_for(domain, &item.path)?;
            self.shown.get(of).copied()
        });
        let construct = self.vocabulary.construct_of(item);
        let path = names::written(&item.path);
        let separator = self.language.separator();
        let of = self.prepared.names.own(domain, &item.path);
        let of = of.and_then(|of| self.by_path.get(of.as_slice()).copied());
        let placed = of.unwrap_or(item);
        let data = ItemData {
            name: path.last().cloned().unwrap_or_default(),
            qualified: path.join(separator),
            construct: construct.map_or_else(|| item.kind.label().to_owned(), |c| c.name.clone()),
            directive: self
                .vocabulary
                .construct_of(placed)
                .filter(|c| c.auto)
                .map(|c| format!("{domain}:auto-{}", c.name)),
            placed: names::written(&placed.path).join(separator),
            is_reexport: item.reexport_of.is_some(),
            groups: self
                .groups
                .get(self.prepared.anchors.of(domain, item).as_str())
                .into_iter()
                .flatten()
                .map(|g| (*g).to_owned())
                .collect(),
            private: item.visibility != Visibility::Public,
            is_module: item.kind.is_module(),
            members: Vec::new(),
            page,
        };
        let at = self.items.len();
        self.items.push(data);
        self.known.entry(key).or_insert(at);
        let mut members = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for member in &item.members {
            if seen.insert(self.prepared.anchors.of(domain, member)) {
                members.push(self.add(member));
            }
        }
        self.items[at].members = members;
        at
    }
}

/// An item, in a template.
#[derive(Debug)]
pub(crate) struct ItemValue {
    pub model: Arc<Model>,
    pub at: usize,
}

/// A page, in a template.
#[derive(Debug)]
pub(crate) struct PageValue {
    pub model: Arc<Model>,
    pub at: usize,
}

/// The item at `at`, or none.
pub(crate) fn item(model: &Arc<Model>, at: Option<usize>) -> Value {
    at.map(|at| {
        Value::from_object(ItemValue {
            model: Arc::clone(model),
            at,
        })
    })
    .into()
}

/// The page at `at`, or none.
fn page(model: &Arc<Model>, at: Option<usize>) -> Value {
    at.map(|at| {
        Value::from_object(PageValue {
            model: Arc::clone(model),
            at,
        })
    })
    .into()
}

/// The items `at`, as a list.
pub(crate) fn items(model: &Arc<Model>, at: &[usize]) -> Value {
    let items: Vec<Value> = at.iter().map(|&at| item(model, Some(at))).collect();
    items.into()
}

/// The pages `at`, as a list.
pub(crate) fn pages(model: &Arc<Model>, at: &[usize]) -> Value {
    let pages: Vec<Value> = at.iter().map(|&at| page(model, Some(at))).collect();
    pages.into()
}

impl Object for ItemValue {
    fn get_value(self: &Arc<Self>, key: &Value) -> Option<Value> {
        let data = self.model.items.get(self.at)?;
        Some(match key.as_str()? {
            "name" => Value::from(&data.name),
            "qualified_name" => Value::from(&data.qualified),
            "construct" => Value::from(&data.construct),
            "directive" => Value::from(data.directive.clone()),
            "groups" => Value::from(data.groups.clone()),
            "private" => Value::from(data.private),
            "is_module" => Value::from(data.is_module),
            "members" => items(&self.model, &data.members),
            "page" => page(&self.model, data.page),
            _ => return None,
        })
    }

    fn enumerate(self: &Arc<Self>) -> Enumerator {
        Enumerator::Str(&[
            "name",
            "qualified_name",
            "construct",
            "directive",
            "groups",
            "private",
            "is_module",
            "members",
            "page",
        ])
    }
}

impl Object for PageValue {
    fn get_value(self: &Arc<Self>, key: &Value) -> Option<Value> {
        let data = self.model.pages.get(self.at)?;
        Some(match key.as_str()? {
            "path" => Value::from(&data.source),
            "title" => Value::from(&data.title),
            "is_module" => Value::from(data.is_module),
            "item" => item(&self.model, data.item),
            _ => return None,
        })
    }

    fn enumerate(self: &Arc<Self>) -> Enumerator {
        Enumerator::Str(&["path", "title", "is_module", "item"])
    }
}
