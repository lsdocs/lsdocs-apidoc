//! The anchors of the extracted items. Two items may have one name: a
//! module and a function, a field and its getter, or a header `rect.h` and
//! the member `h` of `rect`. One of them has the
//! plain anchor of the name, and the others one that says what they are
//! (`py.geo.solve-function`).

use std::collections::{BTreeMap, BTreeSet};

use lsdocs_apidoc::{Item, ItemKind, anchor};
use serde::{Deserialize, Serialize};

use crate::showing::ByKey;
use crate::{Family, Language, Vocabulary, language_of, names};

/// An item's domain and anchor: what tells it from every other one.
pub(crate) type AnchorKey = (String, String);

/// The anchors of the items whose names make the same one, by domain and
/// that. (Those of one path and kind are overloads: one item.)
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Anchors(ByKey<AnchorKey, Vec<Own>>);

/// The anchor of the item of a path and kind.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Own {
    path: Vec<String>,
    kind: ItemKind,
    anchor: String,
}

impl Anchors {
    /// Those of `items`, each naming its domain. Of those of one name, a
    /// module has the plain anchor, else a type, else the first; a header
    /// only if there is nothing else.
    pub fn read<F: Family>(family: &F, items: &[Item]) -> Self {
        let mut at: BTreeMap<(&str, String), Vec<&Item>> = BTreeMap::new();
        for top in items {
            let Some(domain) = top.domain.as_deref() else {
                continue;
            };
            for item in top
                .walk()
                .into_iter()
                .filter(|item| !names::is_aside(&item.path))
            {
                let same = at.entry((domain, anchor(domain, &item.path))).or_default();
                if same
                    .iter()
                    .all(|other| other.kind != item.kind || other.path != item.path)
                {
                    same.push(item);
                }
            }
        }
        let mut out = Self::default();
        for ((domain, plain), mut same) in at {
            if same.len() < 2 {
                continue;
            }
            let vocabulary: Option<Vocabulary> =
                language_of(family, domain).map(Language::vocabulary);
            same.sort_by_key(|item| {
                let header = vocabulary.as_ref().is_some_and(|v| v.is_page(item));
                (header, !item.kind.is_module(), !item.kind.is_type())
            });
            let mut taken = BTreeSet::new();
            let anchors = same.into_iter().map(|item| {
                let mut id = plain.clone();
                if !taken.is_empty() {
                    let construct = vocabulary.as_ref().and_then(|v| v.construct_of(item));
                    let what = construct.map_or_else(|| item.kind.label(), |c| &c.name);
                    id = anchor(&format!("{plain}-{what}"), &[]);
                }
                let mut unique = id.clone();
                for n in 2.. {
                    if taken.insert(unique.clone()) {
                        break;
                    }
                    unique = format!("{id}-{n}");
                }
                Own {
                    path: item.path.clone(),
                    kind: item.kind.clone(),
                    anchor: unique,
                }
            });
            let anchors = anchors.collect();
            out.0.0.insert((domain.to_owned(), plain), anchors);
        }
        out
    }

    /// The anchor of `item`.
    pub fn of(&self, domain: &str, item: &Item) -> String {
        let plain = anchor(domain, &item.path);
        if self.0.0.is_empty() {
            return plain;
        }
        let key = (domain.to_owned(), plain);
        let same = self.0.0.get(&key);
        same.and_then(|same| {
            same.iter()
                .find(|own| own.kind == item.kind && own.path == item.path)
        })
        .map_or(key.1, |own| own.anchor.clone())
    }

    /// The key of `item`.
    pub fn key(&self, domain: &str, item: &Item) -> AnchorKey {
        (domain.to_owned(), self.of(domain, item))
    }
}
