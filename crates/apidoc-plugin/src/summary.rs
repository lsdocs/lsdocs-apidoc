//! The summary an auto directive with `:with-summary:` shows: tables of
//! the members, or of a group's items, by what they are.

use lsdocs_apidoc::docstring::Locator;
use lsdocs_apidoc::{Item, ItemKind};
use lsdocs_plugin_sdk::doctree::{Node, Table, TableCell, TableRow};
use lsdocs_plugin_sdk::protocol::Origin;

use crate::render::{Parsed, Renderer, code, field_title, link};
use crate::{Language, State, Vocabulary, names};

/// A row of a summary.
struct Row<'s> {
    /// What it shows as the item's name.
    name: String,
    item: &'s Item,
    /// What it shows about it.
    about: Vec<Node>,
}

impl<L: Language> Renderer<'_, L> {
    /// The summary of `item`'s members, modules included: those are not
    /// shown with it.
    pub async fn member_summary(
        &self,
        item: &Item,
        page: &str,
        state: &State,
        parsed: &Parsed,
    ) -> Vec<Node> {
        let rows = item.members.iter().flat_map(|member| {
            let items = self.summarized(member, state);
            let name = self.name_in(&member.path, &item.path);
            items.into_iter().map(move |item| Row {
                name: name.clone(),
                item,
                about: Vec::new(),
            })
        });
        self.tables(rows.collect(), page, state, parsed).await
    }

    /// The items a summary has rows for, for `member`: itself, or those a
    /// re-export is a name of.
    fn summarized<'s>(&self, member: &'s Item, state: &'s State) -> Vec<&'s Item> {
        let domain = self.language.domain();
        let of = state.names.0.stands_for(domain, &member.path);
        let mut items: Vec<&Item> = of
            .into_iter()
            .flat_map(|of| state.items.0.at(domain, of))
            .collect();
        if items.is_empty() {
            items.push(member);
        }
        items
    }

    /// Parses what the summary of `item`'s members shows of their doc
    /// comments, or with `alone`, what that of a group shows of `item`'s.
    pub async fn parse_summary(
        &self,
        item: &Item,
        alone: bool,
        page: &str,
        state: &State,
        known: &Parsed,
    ) -> Parsed {
        let items = if alone {
            vec![item]
        } else {
            let members = item.members.iter();
            members.flat_map(|m| self.summarized(m, state)).collect()
        };
        let pieces = items.into_iter().filter_map(|item| {
            let (item, body, origin) = self.said(item)?;
            Some((self.syntax_of(item), body, origin))
        });
        self.parse_pieces(pieces.collect(), page, known).await
    }

    /// The body of `item`'s doc comment, or of the first overload's that
    /// says something, with the overload and where it is from.
    fn said<'s>(&self, item: &'s Item) -> Option<(&'s Item, String, Option<Origin>)> {
        item.declarations().find_map(|one| {
            let docs = self.docs(one).filter(|d| !d.body.trim().is_empty())?;
            let written = self.text(one).unwrap_or_default().0;
            let locator = Locator::new(&written, &one.docs_map);
            let origin = self.origin(one, &locator, &docs, &docs.body);
            Some((one, docs.body, origin))
        })
    }

    /// The summary of `items`, those of a group, by their full names.
    pub async fn group_summary(
        &self,
        items: &[&Item],
        page: &str,
        state: &State,
        parsed: &Parsed,
    ) -> Vec<Node> {
        let rows = items.iter().map(|item| Row {
            name: self.name_in(&item.path, &[]),
            item,
            about: Vec::new(),
        });
        self.tables(rows.collect(), page, state, parsed).await
    }

    /// `path` as the members of `parent` are called: what differs of it.
    /// That is more than the last part for one named by its own form of
    /// the parent (`Stack<Square>::push`).
    fn name_in(&self, path: &[String], parent: &[String]) -> String {
        let around = parent.split_last().map_or(parent, |(_, around)| around);
        let rest = path
            .strip_prefix(parent)
            .or_else(|| path.strip_prefix(around))
            .filter(|rest| !rest.is_empty())
            .unwrap_or(path);
        names::written(rest).join(self.language.separator())
    }

    /// A titled table for each kind of item among `rows`, in the order
    /// they come. Rows of one item (overloads) are one.
    async fn tables(
        &self,
        rows: Vec<Row<'_>>,
        page: &str,
        state: &State,
        parsed: &Parsed,
    ) -> Vec<Node> {
        // Its problems are reported where the item is documented.
        let quiet = self.quiet();
        let mut tables: Vec<(String, Vec<Row<'_>>)> = Vec::new();
        for mut row in rows {
            let title = plural(&construct_label(self.vocabulary(), row.item));
            let at = match tables.iter().position(|(t, _)| *t == title) {
                Some(at) => at,
                None => {
                    tables.push((title, Vec::new()));
                    tables.len() - 1
                }
            };
            let rows = &mut tables[at].1;
            let known = rows
                .iter()
                .position(|r| r.name == row.name && r.item.path == row.item.path);
            if known.is_some_and(|i| !rows[i].about.is_empty()) {
                continue;
            }
            row.about = quiet.first_paragraph(row.item, page, state, parsed).await;
            match known {
                Some(i) => rows[i].about = row.about,
                None => rows.push(row),
            }
        }
        let mut out = Vec::new();
        for (title, rows) in tables {
            out.push(field_title(&title));
            let rows = rows.into_iter().map(|row| {
                let cells = [vec![self.name(&row, page, state)], row.about];
                Node::TableRow(TableRow {
                    children: cells
                        .into_iter()
                        .zip([true, false])
                        .map(|(children, header)| {
                            Node::TableCell(TableCell {
                                header,
                                children,
                                ..TableCell::default()
                            })
                        })
                        .collect(),
                    ..TableRow::default()
                })
            });
            out.push(Node::Table(Table {
                children: rows.collect(),
                ..Table::default()
            }));
        }
        out
    }

    /// The name of `row`'s item, a link if a page has it.
    fn name(&self, row: &Row<'_>, page: &str, state: &State) -> Node {
        let (domain, item) = (self.language.domain(), row.item);
        // `operator()` has its own.
        let called = item.kind.links_with_parentheses()
            && self.language.shows_parentheses(&item.kind, &item.path)
            && !row.name.ends_with(')');
        let parentheses = if called { "()" } else { "" };
        let name = code(&format!("{}{parentheses}", row.name));
        let entries = || state.index.0.at(domain, &item.path);
        // One of another kind may be this item, described by hand, unless
        // it is another item of the name.
        let by_hand = |kind: &ItemKind| {
            let mut same_name = state.items.0.at(domain, &item.path);
            kind.is_module() == item.kind.is_module() && !same_name.any(|i| i.kind == *kind)
        };
        let entry = entries()
            .find(|e| e.kind == item.kind)
            .or_else(|| entries().find(|e| by_hand(&e.kind)));
        match entry {
            Some(entry) => link(page, &entry.page, Some(&entry.anchor), vec![name]),
            None => name,
        }
    }

    /// What the first paragraph of `item`'s doc comment holds, or of the
    /// first overload's that says something, its references resolved.
    async fn first_paragraph(
        &self,
        item: &Item,
        page: &str,
        state: &State,
        parsed: &Parsed,
    ) -> Vec<Node> {
        let Some((item, body, origin)) = self.said(item) else {
            return Vec::new();
        };
        let piece = vec![(self.syntax_of(item), body.clone(), origin.clone())];
        let more = self.parse_pieces(piece, page, parsed).await;
        let key = self.key_of(item, &body, origin.as_ref());
        let nodes = parsed.get(&key).or_else(|| more.get(&key));
        let nodes = self.for_page(item, nodes.cloned().unwrap_or_default());
        let nodes = self.put(item, nodes);
        let Some(mut nodes) = first_in(nodes) else {
            return Vec::new();
        };
        drop_ids(&mut nodes);
        self.resolve(&mut nodes, item, page, &state.index.0);
        unresolved_as_text(&mut nodes);
        nodes
    }
}

/// What the first paragraph of `nodes` holds, headings before it passed
/// over.
fn first_in(nodes: Vec<Node>) -> Option<Vec<Node>> {
    nodes.into_iter().find_map(|node| match node {
        Node::Paragraph(paragraph) => Some(paragraph.children),
        Node::Section(section) => first_in(section.children),
        _ => None,
    })
}

/// Drops what may be on a page only once: ids, and references to
/// footnotes, which are with the documentation.
fn drop_ids(nodes: &mut Vec<Node>) {
    nodes.retain(|n| {
        !matches!(
            n,
            Node::Anchor(_) | Node::ObjectTarget(_) | Node::FootnoteReference(_)
        )
    });
    for node in nodes {
        if let Some(children) = node.children_mut() {
            drop_ids(children);
        }
    }
}

/// Leaves what references not resolved show in their place: whether
/// anything else has their target is found, and reported, where the item
/// is documented.
fn unresolved_as_text(nodes: &mut Vec<Node>) {
    let taken = std::mem::take(nodes);
    for mut node in taken {
        if let Node::PendingReference(reference) = node {
            nodes.extend(reference.children);
            continue;
        }
        if let Some(children) = node.children_mut() {
            unresolved_as_text(children);
        }
        nodes.push(node);
    }
}

/// What `item` is, in words: its construct, or the generic one of its kind.
fn construct_label(vocabulary: &Vocabulary, item: &Item) -> String {
    let generic = |kind: &ItemKind| {
        let of_kind = vocabulary.constructs.iter().find(|c| c.kind == *kind);
        of_kind.map(|c| c.name.clone())
    };
    match item.construct.clone().or_else(|| generic(&item.kind)) {
        Some(construct) => construct.replace('-', " "),
        // A language without a word of its own for them.
        None if item.kind == ItemKind::Variant => "enum member".to_owned(),
        None => item.kind.label().to_owned(),
    }
}

/// `label` as a title for many of them: `Type aliases`.
fn plural(label: &str) -> String {
    let consonant_y = label
        .strip_suffix('y')
        .filter(|stem| !stem.ends_with(['a', 'e', 'i', 'o', 'u']));
    let many = match consonant_y {
        Some(stem) => format!("{stem}ies"),
        None if label.ends_with(['s', 'x']) || label.ends_with("ch") => format!("{label}es"),
        None => format!("{label}s"),
    };
    let mut chars = many.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::plural;

    #[test]
    fn plurals() {
        let labels = ["class", "property", "type alias", "static method", "enum"];
        assert_eq!(
            labels.map(plural),
            [
                "Classes",
                "Properties",
                "Type aliases",
                "Static methods",
                "Enums"
            ]
        );
    }
}
