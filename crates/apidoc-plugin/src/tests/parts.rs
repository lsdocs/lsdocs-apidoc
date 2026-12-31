//! The parts of an item: its signatures, what is below them, and the
//! titled parts of its documentation.

#![allow(clippy::unwrap_used, clippy::panic)]

use lsdocs_plugin_sdk::doctree::{Custom, Document, Node, plain_text};
use serde_json::{Value, json};

use super::{block, body, build, items, shown_block};

/// The parts of the item `node` is: `item(signature body(item(signature)))`,
/// without the nodes that are none.
fn shape(node: &Node) -> String {
    let mut out = Vec::new();
    parts(node, &mut out);
    out.join(" ")
}

fn parts(node: &Node, out: &mut Vec<String>) {
    let mut inner = Vec::new();
    for child in node.children() {
        parts(child, &mut inner);
    }
    let name = match node {
        Node::Custom(c) => match c.kind.strip_prefix("api-") {
            Some("field") => format!("field:{}", c.attrs["name"].as_str().unwrap()),
            Some(name) => name.to_owned(),
            None => return out.extend(inner),
        },
        _ => return out.extend(inner),
    };
    out.push(match inner.is_empty() {
        true => name,
        false => format!("{name}({})", inner.join(" ")),
    });
}

/// `text` as a page, without problems.
async fn page(text: &str, options: Value) -> Document {
    let out = build(&[("a.md", text)], options).await;
    let (doc, diagnostics) = out.into_iter().next().unwrap();
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    doc
}

fn custom(node: &Node) -> &Custom {
    match node {
        Node::Custom(c) => c,
        _ => panic!("{node:#?}"),
    }
}

const GREETER: &str = "```{fk:auto-class} pkg.Greeter\n```\n";

#[tokio::test]
async fn an_item_has_a_signature_and_a_body() {
    let options = json!({"items": items(), "doc_style": "google"});
    let doc = page(GREETER, options).await;
    let greeter = block(&doc, "fk.pkg.Greeter");
    assert_eq!(
        shape(greeter),
        "item(signature body(item(signature body(field:parameters field:returns))))"
    );
    // The target, the signature and the body, and nothing beside them.
    let [Node::ObjectTarget(_), signature, below] = greeter.children() else {
        panic!("{greeter:#?}")
    };
    assert!(matches!(signature.children(), [Node::CodeBlock(_)]));
    assert_eq!(plain_text(below.children()[0].children()), "Greets people.");
    // They are where the directive is, for editors.
    assert!(signature.span().is_some() && below.span().is_some());
}

#[tokio::test]
async fn an_item_without_documentation_has_no_body() {
    // The second says nothing that is shown.
    for docs in ["", "```{fk:current-module} pkg\n```\n"] {
        let items = json!([{"kind": "function", "path": ["f"], "docs": docs}]);
        let doc = page("```{fk:auto-function} f\n```\n", json!({"items": items})).await;
        assert_eq!(shape(block(&doc, "fk.f")), "item(signature)", "{docs}");
    }
}

/// A class with these `overloads`, the documentation of each.
fn overloaded(overloads: [&str; 2]) -> Value {
    let overloads = overloads.map(|docs| {
        json!({"kind": "class", "path": ["C"], "docs": docs, "signature": {"text": "class C"}})
    });
    json!({
        "kind": "class", "path": ["C"], "overloads": overloads,
        "members": [{"kind": "method", "path": ["C", "m"]}]
    })
}

#[tokio::test]
async fn overloads_with_a_comment_each() {
    let text = "```{fk:auto-class} C\n:with-summary:\n```\n";
    let options = json!({"items": [overloaded(["One.", "Two."])]});
    let doc = page(text, options).await;
    let item = block(&doc, "fk.C");
    assert_eq!(
        shape(item),
        "item(signature body signature body(item(signature)))"
    );
    let two = body(item);
    assert_eq!(plain_text(two[0].children()), "Two.");
    assert!(two.iter().any(|n| matches!(n, Node::Table(_))), "{two:#?}");

    // So is what a re-export stands for.
    let mut other = overloaded(["One.", "Two."]);
    other["kind"] = json!({"other": "re-export"});
    other["reexport_of"] = json!(["D"]);
    let items = json!([other, {"kind": "class", "path": ["D"]}]);
    let text = "```{fk:auto-class} D\n```\n\n```{fk:auto-module} M\n```\n";
    let items = json!([items[1], {"kind": "module", "path": ["M"], "members": [items[0]]}]);
    let doc = page(text, json!({ "items": items })).await;
    let item = shown_block(&doc, &["C"]);
    let texts: Vec<_> = body(item)
        .iter()
        .map(|n| plain_text(n.children()))
        .collect();
    assert_eq!(texts[..2], ["Two.", "Re-export of D."]);
}

#[tokio::test]
async fn overloads_sharing_a_comment() {
    let mut item = overloaded(["", "Both."]);
    item["members"] = json!([]);
    let doc = page("```{fk:auto-class} C\n```\n", json!({"items": [item]})).await;
    let item = block(&doc, "fk.C");
    assert_eq!(shape(item), "item(signature body)");
    assert_eq!(super::codes(item), ["class C\nclass C"]);
}

#[tokio::test]
async fn an_item_described_by_hand() {
    let text = "````{fk:function} f(x)\nSays.\n\n```{fk:method} m()\n```\n````\n\n\
                ```{fk:function} g()\n```\n\n\
                ````{fk:function} h()\n```{fk:current-module} pkg\n```\n````\n";
    let doc = page(text, json!({"items": []})).await;
    let f = block(&doc, "fk.f");
    assert_eq!(shape(f), "item(signature body(item(signature)))");
    assert!(f.children().iter().all(|n| n.span().is_some()));
    assert_eq!(plain_text(body(f)[0].children()), "Says.");
    assert_eq!(shape(block(&doc, "fk.g")), "item(signature)");
    assert_eq!(shape(block(&doc, "fk.h")), "item(signature)");
}

#[tokio::test]
async fn each_titled_part_is_a_field() {
    let jsdoc = "Does.\n\n@param a A.\n@typeParam T A type.\n@returns It.\n@yields More.\n\
                 @throws E Never.\n@property p A part.\n@example\nf()\n@note Mind.\n\
                 @Usage\nSo.\n@see g\n";
    let doxygen = "Does.\n\n\\param a A.\n\\tparam T A type.\n\\return It.\n\\retval 0 None.\n\
                   \\throws E Never.\n\\pre So.\n\\see g\n";
    let (parameters, types) = (
        ("parameters", "Parameters"),
        ("type-parameters", "Type parameters"),
    );
    let (returns, raises) = (("returns", "Returns"), ("raises", "Raises"));
    let see_also = ("see-also", "See also");
    for (style, docs, expected) in [
        (
            "jsdoc",
            jsdoc,
            vec![
                parameters,
                types,
                returns,
                ("yields", "Yields"),
                raises,
                ("attributes", "Attributes"),
                ("examples", "Example"),
                ("section", "Usage"),
                see_also,
            ],
        ),
        (
            "doxygen",
            doxygen,
            vec![
                parameters,
                types,
                returns,
                ("return-values", "Return values"),
                raises,
                ("section", "Precondition"),
                see_also,
            ],
        ),
    ] {
        let items = json!([{"kind": "function", "path": ["f"], "docs": docs}]);
        let options = json!({"items": items, "doc_style": style});
        let doc = page("```{fk:auto-function} f\n```\n", options).await;
        let shown = body(block(&doc, "fk.f"));
        let fields: Vec<(String, String)> = shown
            .iter()
            .filter_map(|n| match n {
                Node::Custom(c) if c.kind == "api-field" => {
                    assert!(c.children.len() > 1, "{c:#?}");
                    let title = plain_text(c.children[0].children());
                    Some((c.attrs["name"].as_str().unwrap().to_owned(), title))
                }
                _ => None,
            })
            .collect();
        let expected: Vec<(String, String)> = expected
            .into_iter()
            .map(|(name, title)| (name.to_owned(), title.to_owned()))
            .collect();
        assert_eq!(fields, expected);
        let notes = shown
            .iter()
            .filter(|n| matches!(n, Node::Admonition(a) if a.kind == "note"));
        assert_eq!(notes.count(), usize::from(style == "jsdoc"));
    }
}

#[tokio::test]
async fn the_item_has_its_full_name() {
    let text = format!("{GREETER}\n```{{fk:function}} other.f()\n```\n");
    let doc = page(&text, json!({"items": items()})).await;
    let name = |id: &str| custom(block(&doc, id)).attrs["name"].clone();
    assert_eq!(name("fk.pkg.Greeter.greet"), "pkg.Greeter.greet");
    assert_eq!(name("fk.other.f"), "other.f");
}
