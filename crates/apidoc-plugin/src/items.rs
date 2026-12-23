//! The extracted items, found by their paths.

use std::collections::{BTreeMap, HashMap};

use lsdocs_apidoc::Item;
use serde::{Deserialize, Serialize};

/// The extracted items: the top-level ones, each with its members.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "Vec<Item>", into = "Vec<Item>")]
pub(crate) struct Items {
    tops: Vec<Item>,
    /// Where the items of each domain and path are: the position of the
    /// top-level one, then of the member in each.
    places: BTreeMap<String, HashMap<Vec<String>, Vec<Vec<usize>>>>,
}

impl From<Vec<Item>> for Items {
    fn from(tops: Vec<Item>) -> Self {
        fn add(
            item: &Item,
            place: &mut Vec<usize>,
            places: &mut HashMap<Vec<String>, Vec<Vec<usize>>>,
        ) {
            places
                .entry(item.path.clone())
                .or_default()
                .push(place.clone());
            for (i, member) in item.members.iter().enumerate() {
                place.push(i);
                add(member, place, places);
                place.pop();
            }
        }
        let mut places: BTreeMap<String, HashMap<_, _>> = BTreeMap::new();
        for (i, top) in tops.iter().enumerate() {
            if let Some(domain) = &top.domain {
                let places = places.entry(domain.clone()).or_default();
                add(top, &mut vec![i], places);
            }
        }
        Self { tops, places }
    }
}

impl From<Items> for Vec<Item> {
    fn from(items: Items) -> Self {
        items.tops
    }
}

impl Items {
    /// The top-level items.
    pub fn tops(&self) -> &[Item] {
        &self.tops
    }

    /// The items of `domain` at `path`, in order.
    pub fn at(&self, domain: &str, path: &[String]) -> impl DoubleEndedIterator<Item = &Item> {
        self.places
            .get(domain)
            .and_then(|places| places.get(path))
            .into_iter()
            .flatten()
            .filter_map(|place| {
                let (top, members) = place.split_first()?;
                members
                    .iter()
                    .try_fold(self.tops.get(*top)?, |item, i| item.members.get(*i))
            })
    }
}
