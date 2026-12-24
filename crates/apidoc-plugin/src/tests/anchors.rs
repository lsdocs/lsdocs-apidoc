//! Items of one name: each has an anchor of its own.

#![allow(clippy::unwrap_used, clippy::panic)]

use lsdocs_plugin_sdk::doctree::{Document, Node};
use serde_json::{Value, json};

use super::{build, build_run, links};

/// The ids of the items on `doc`, in order.
fn ids(doc: &Document) -> Vec<&str> {
    doc.descendants()
        .filter_map(|n| match n {
            Node::ObjectTarget(t) => Some(t.id.as_str()),
            _ => None,
        })
        .collect()
}

/// `pkg.C`, whose attribute and method are both `top`.
fn field_and_getter() -> Value {
    json!({"items": [{"kind": "module", "path": ["pkg"], "members": [
        {"kind": "class", "path": ["pkg", "C"], "members": [
            {"kind": "field", "path": ["pkg", "C", "top"], "docs": "The field."},
            {"kind": "method", "path": ["pkg", "C", "top"], "docs": "The getter."},
        ]},
    ]}]})
}

#[tokio::test]
async fn attribute_and_method_of_one_name() {
    let md = "```{fk:auto-class} pkg.C\n:with-summary:\n```\n\n\
              {fk:attr}`the field <pkg.C.top>` {fk:meth}`the getter <pkg.C.top>`\n";
    let out = build(&[("guide.md", md)], field_and_getter()).await;
    let (doc, diagnostics) = &out[0];
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(
        ids(doc),
        ["fk.pkg.C", "fk.pkg.C.top", "fk.pkg.C.top-method"]
    );
    assert_eq!(
        links(&doc.children),
        [
            // The summary's.
            "top -> #fk.pkg.C.top",
            "top() -> #fk.pkg.C.top-method",
            "the field -> #fk.pkg.C.top",
            "the getter -> #fk.pkg.C.top-method",
        ]
    );
}

#[tokio::test]
async fn each_is_placed_on_its_own() {
    let run = build_run(
        &[
            ("a.md", "```{fk:auto-attribute} pkg.C.top\n```\n"),
            ("b.md", "```{fk:auto-method} pkg.C.top\n```\n"),
            (
                "c.md",
                "{fk:attr}`f <pkg.C.top>` {fk:meth}`g <pkg.C.top>`\n",
            ),
        ],
        field_and_getter(),
    )
    .await;
    assert!(
        run.project_diagnostics.is_empty(),
        "{:?}",
        run.project_diagnostics
    );
    let docs = run.into_documents();
    assert_eq!(ids(&docs[0]), ["fk.pkg.C.top"]);
    assert_eq!(ids(&docs[1]), ["fk.pkg.C.top-method"]);
    assert_eq!(
        links(&docs[2].children),
        ["f -> a.md#fk.pkg.C.top", "g -> b.md#fk.pkg.C.top-method"]
    );
}

/// A header `rect.h` and the member `h` of `rect` are written alike: the
/// member keeps the anchor.
#[tokio::test]
async fn header_named_like_a_member() {
    let items = json!({"items": [{
        "kind": "module", "construct": "header", "domain": "c", "path": ["rect.h"],
        "docs": "Boxes.",
        "members": [{"kind": "function", "path": ["rect", "h"], "docs": "The height."}],
    }]});
    let md = "```{c:auto-header} rect.h\n```\n\n{c:func}`h <rect.h>`\n";
    let out = super::build_family(&[("guide.md", md)], items).await;
    let (doc, diagnostics) = &out.documents[0];
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(ids(doc), ["c.rect.h-header", "c.rect.h"]);
    assert_eq!(links(&doc.children), ["h -> #c.rect.h"]);
}

/// A module has the plain anchor, wherever it is in the source.
#[tokio::test]
async fn function_of_a_modules_name() {
    let items = json!({"items": [{"kind": "module", "path": ["pkg"], "members": [
        {"kind": "function", "path": ["pkg", "solve"], "docs": "Solves."},
        {"kind": "module", "path": ["pkg", "solve"], "docs": "Solvers."},
    ]}]});
    let md = "```{fk:auto-module} pkg\n```\n\n```{fk:auto-module} pkg.solve\n```\n\n\
              {fk:mod}`m <pkg.solve>` {fk:func}`f <pkg.solve>`\n";
    let out = build(&[("guide.md", md)], items).await;
    assert!(out[0].1.is_empty(), "{:?}", out[0].1);
    assert_eq!(
        ids(&out[0].0),
        ["fk.pkg", "fk.pkg.solve-function", "fk.pkg.solve"]
    );
    assert_eq!(
        links(&out[0].0.children),
        ["m -> #fk.pkg.solve", "f -> #fk.pkg.solve-function"]
    );
}

/// What a doc comment places is left out of the members, not another of
/// its name.
#[tokio::test]
async fn doc_comment_places_one_of_them() {
    let mut items = field_and_getter();
    items["items"][0]["members"][0]["docs"] =
        json!("A class.\n\n```{fk:auto-method} pkg.C.top\n```\n");
    let out = build(&[("guide.md", "```{fk:auto-class} pkg.C\n```\n")], items).await;
    assert_eq!(
        ids(&out[0].0),
        ["fk.pkg.C", "fk.pkg.C.top-method", "fk.pkg.C.top"]
    );
}

/// Overloads are one item.
#[tokio::test]
async fn overloads_share_theirs() {
    let items = json!({"items": [{"kind": "module", "path": ["pkg"], "members": [
        {"kind": "function", "path": ["pkg", "f"], "docs": "One."},
        {"kind": "function", "path": ["pkg", "f"], "docs": "Two."},
    ]}]});
    let page = "```{fk:auto-module} pkg\n```\n\n{fk:func}`f <pkg.f>`\n";
    let out = build(&[("guide.md", page)], items).await;
    assert!(
        ids(&out[0].0).iter().all(|id| !id.contains('-')),
        "{:?}",
        ids(&out[0].0)
    );
    assert_eq!(links(&out[0].0.children), ["f -> #fk.pkg.f"]);
}
