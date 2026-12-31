//! The parts of an item on a page, for the renderers: its signatures, what
//! is below each, and the titled parts of the documentation.

use lsdocs_apidoc::Item;
use lsdocs_plugin_sdk::doctree::{CodeBlock, Custom, Node};
use serde_json::{Value, json};

use crate::Language;

fn part(kind: &str, attr: Option<(&str, Value)>, children: Vec<Node>) -> Node {
    Node::Custom(Custom {
        span: None,
        kind: kind.to_owned(),
        attrs: attr
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value))
            .collect(),
        children,
    })
}

/// Asks for `node`, an `api-item` with an anchor, to be listed in its page's
/// table of contents, as `title`.
pub(crate) fn list(node: &mut Node, title: &str) {
    if let Node::Custom(c) = node {
        let toc = json!({
            "title": title,
            "name": c.attrs.get("name"),
            "kind": c.attrs.get("item_kind"),
        });
        c.attrs.insert(TOC.to_owned(), toc);
    }
}

/// The attribute by which any node asks to be listed.
pub(crate) const TOC: &str = "toc";

/// The signatures in `code`, one or several that share what is below them.
/// `names` are the byte ranges of the item's own name in it.
pub(crate) fn signature(code: CodeBlock, names: Vec<[u32; 2]>) -> Node {
    let names = (!names.is_empty()).then(|| ("names", json!(names)));
    part("api-signature", names, vec![Node::CodeBlock(code)])
}

/// Where the own name of `item` is in `code`, in which its signature starts
/// at `start`: what `language` says, but for where there is no text.
pub(crate) fn names_at(
    language: &impl Language,
    item: &Item,
    start: usize,
    code: &str,
) -> Vec<[u32; 2]> {
    let range = |at: [u32; 2]| {
        let [from, to] = at.map(|at| start + at as usize);
        code.get(from..to).filter(|name| !name.is_empty())?;
        Some([u32::try_from(from).ok()?, u32::try_from(to).ok()?])
    };
    let names = language.signature_names(item);
    names.into_iter().filter_map(range).collect()
}

/// What is below a signature: documentation, and the items in this one.
/// `None` if there is nothing.
pub(crate) fn body(children: Vec<Node>) -> Option<Node> {
    (!children.is_empty()).then(|| part("api-body", None, children))
}

/// Whether `node` is a body that shows nothing: what was in it is gone, or
/// only says the scope of what comes after it there.
pub(crate) fn is_empty_body(node: &Node) -> bool {
    let is_marker = |n: &Node| matches!(n, Node::Custom(c) if c.kind == "api-scope");
    matches!(node, Node::Custom(c) if c.kind == "api-body" && c.children.iter().all(is_marker))
}

/// A titled part of the documentation: `children`, the title first.
pub(crate) fn field(name: &str, children: Vec<Node>) -> Node {
    part("api-field", Some(("name", json!(name))), children)
}
