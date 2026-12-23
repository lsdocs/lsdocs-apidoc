//! A placed doc comment's headings, nested below the page's.

#![allow(clippy::unwrap_used, clippy::panic)]

use lsdocs_plugin_sdk::doctree::{Document, Node, plain_text};
use serde_json::{Value, json};

use super::build;

/// The module `pkg` with the function `helper`, with these doc comments.
fn items(pkg: &str, helper: &str) -> Value {
    json!({"items": [{
        "kind": "module",
        "path": ["pkg"],
        "docs": pkg,
        "members": [{"kind": "function", "path": ["pkg", "helper"], "docs": helper}]
    }]})
}

/// Each heading of `doc`, with its level.
fn headings(doc: &Document) -> Vec<(u8, String)> {
    doc.descendants()
        .filter_map(|n| match n {
            Node::Heading(h) => Some((h.level, plain_text(&h.children))),
            _ => None,
        })
        .collect()
}

fn expect(found: &[(u8, String)], wanted: &[(u8, &str)]) {
    let found: Vec<(u8, &str)> = found.iter().map(|(l, t)| (*l, t.as_str())).collect();
    assert_eq!(found, wanted);
}

#[tokio::test]
async fn doc_headings_nest_below_the_page_heading() {
    let page = "# API\n\n## Shapes\n\n```{fk:auto-module} pkg\n```\n\n## After\n";
    let docs = "Text.\n\n# Helpers\n\nText.\n\n### Deeper\n\nText.\n";
    let out = build(&[("guide.md", page)], items(docs, "# Notes\n\nText.\n")).await;
    expect(
        &headings(&out[0].0),
        &[
            (1, "API"),
            (2, "Shapes"),
            (3, "Helpers"),
            (4, "Deeper"),
            (3, "Notes"),
            (2, "After"),
        ],
    );
}

#[tokio::test]
async fn placed_inside_a_doc_heading_nests_below_it() {
    let page = "# API\n\n```{fk:auto-module} pkg\n:no-members:\n```\n";
    let docs = "# Helpers\n\n```{fk:auto-function} helper\n```\n";
    let out = build(&[("guide.md", page)], items(docs, "# Notes\n\nText.\n")).await;
    expect(
        &headings(&out[0].0),
        &[(1, "API"), (2, "Helpers"), (3, "Notes")],
    );
}

#[tokio::test]
async fn levels_stop_at_six() {
    let page =
        "# 1\n\n## 2\n\n### 3\n\n#### 4\n\n##### 5\n\n```{fk:auto-module} pkg\n:no-members:\n```\n";
    let out = build(&[("guide.md", page)], items("# A\n\n## B\n", "")).await;
    let found = headings(&out[0].0);
    expect(&found[5..], &[(6, "A"), (6, "B")]);
}
