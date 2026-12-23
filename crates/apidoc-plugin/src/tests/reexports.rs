//! Re-exports: the names they give items, and what their modules show.

#![allow(clippy::unwrap_used, clippy::panic)]

use lsdocs_plugin_sdk::doctree::{Document, Node, plain_text};
use lsdocs_plugin_sdk::testing::TestRun;
use serde_json::{Value, json};

use super::{build_run, link_targets, shown_block};

/// Where the links under `nodes` go.
fn links(nodes: &[Node]) -> Vec<String> {
    super::links(nodes)
        .iter()
        .map(|l| l.rsplit(" -> ").next().unwrap().to_owned())
        .collect()
}

fn module(path: &[&str], members: Vec<Value>) -> Value {
    json!({"kind": "module", "path": path, "members": members})
}

fn reexport(path: &[&str], of: &[&str]) -> Value {
    json!({
        "kind": {"other": "re-export"}, "path": path, "reexport_of": of,
        "signature": {"text": format!("from x import {}", path[path.len() - 1])},
    })
}

/// `geo`, which re-exports `Square` of its module `shapes`.
fn geo() -> Value {
    module(
        &["geo"],
        vec![
            reexport(&["geo", "Square"], &["geo", "shapes", "Square"]),
            module(
                &["geo", "shapes"],
                vec![json!({
                    "kind": "class", "path": ["geo", "shapes", "Square"],
                    "docs": "Has corners.\n\n:group: figures",
                    "members": [{
                        "kind": "method", "path": ["geo", "shapes", "Square", "area"],
                        "docs": "Its area.",
                    }],
                })],
            ),
        ],
    )
}

async fn run(items: Value, pages: &[(&str, &str)]) -> TestRun {
    build_run(pages, json!({ "items": items })).await
}

fn warnings(out: &TestRun) -> Vec<String> {
    out.project_diagnostics
        .iter()
        .chain(out.documents.iter().flat_map(|(_, d)| d))
        .map(|d| d.message.clone())
        .collect()
}

fn page<'a>(out: &'a TestRun, source: &str) -> &'a Document {
    &out.documents
        .iter()
        .find(|(d, _)| d.source == source)
        .unwrap()
        .0
}

/// The names of the items `doc` shows.
fn shown(doc: &Document) -> Vec<String> {
    doc.descendants()
        .filter_map(|n| match n {
            Node::Custom(c) if c.kind == "api-item" => {
                let path: Vec<String> =
                    serde_json::from_value(c.attrs.get("scope").unwrap().clone()).unwrap();
                Some(path.join("."))
            }
            _ => None,
        })
        .collect()
}

const PLACE: &str = "```{fk:auto-class} geo.Square\n```\n";

#[tokio::test]
async fn a_reexport_names_its_item() {
    let refs = "{fk:class}`geo.Square` {fk:func}`geo.Square.area` {fk:class}`Square` {fk:class}`geo.shapes.Square`\n";
    let out = run(json!([geo()]), &[("a.md", PLACE), ("b.md", refs)]).await;
    assert_eq!(warnings(&out), Vec::<String>::new());
    assert_eq!(
        shown(page(&out, "a.md")),
        ["geo.shapes.Square", "geo.shapes.Square.area"]
    );
    let to = |what: &str| format!("a.md#fk.geo.shapes.Square{what}");
    assert_eq!(
        links(&page(&out, "b.md").children),
        [to(""), to(".area"), to(""), to("")]
    );
    let targets = link_targets(&out);
    for name in ["geo.Square", "geo.Square.area", "geo.shapes.Square"] {
        assert!(targets.iter().any(|(n, _, _)| n == name), "{targets:?}");
    }
}

#[tokio::test]
async fn placing_both_names_is_placing_twice() {
    let other = "```{fk:auto-class} geo.shapes.Square\n```\n";
    let out = run(json!([geo()]), &[("a.md", PLACE), ("b.md", other)]).await;
    let warnings = warnings(&out);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].contains("already placed on `a.md`"),
        "{warnings:?}"
    );
}

/// The module that re-exports an item shows it, unless another place does.
#[tokio::test]
async fn a_module_shows_what_no_other_place_does() {
    let geo_page = "```{fk:auto-module} geo\n```\n";
    let shapes_page = "```{fk:auto-module} geo.shapes\n```\n";
    let out = run(json!([geo()]), &[("a.md", geo_page)]).await;
    assert_eq!(warnings(&out), Vec::<String>::new());
    assert_eq!(
        shown(page(&out, "a.md")),
        ["geo", "geo.shapes.Square", "geo.shapes.Square.area"]
    );
    let targets = link_targets(&out);
    assert!(targets.contains(&(
        "geo.Square.area".into(),
        "a.md".into(),
        "fk.geo.shapes.Square.area".into()
    )));
    // Also when that is a later page.
    let out = run(json!([geo()]), &[("a.md", geo_page), ("b.md", shapes_page)]).await;
    assert_eq!(warnings(&out), Vec::<String>::new());
    assert_eq!(shown(page(&out, "a.md")), ["geo", "geo.Square"]);
    let entry = shown_block(page(&out, "a.md"), &["geo", "Square"]);
    assert!(plain_text(std::slice::from_ref(entry)).contains("Re-export of geo.shapes.Square."));
    assert_eq!(
        links(std::slice::from_ref(entry)),
        ["b.md#fk.geo.shapes.Square"]
    );
    let to: Vec<_> = link_targets(&out)
        .into_iter()
        .filter(|(n, _, _)| n == "geo.Square")
        .collect();
    assert_eq!(
        to,
        [(
            "geo.Square".to_owned(),
            "b.md".to_owned(),
            "fk.geo.shapes.Square".to_owned()
        )]
    );
}

/// Shown on two pages by one module, it is whole on both.
#[tokio::test]
async fn a_module_on_two_pages_shows_the_same() {
    let place = "```{fk:auto-module} geo\n```\n";
    let out = run(json!([geo()]), &[("a.md", place), ("b.md", place)]).await;
    for source in ["a.md", "b.md"] {
        let doc = page(&out, source);
        assert_eq!(shown(doc).len(), 3, "{source}");
        assert!(plain_text(&doc.children).contains("Its area."), "{source}");
    }
    assert_eq!(warnings(&out).len(), 1, "{:?}", warnings(&out));
}

/// The doc comment of a module lays out what it re-exports.
#[tokio::test]
async fn a_module_lays_out_its_reexports() {
    for place in [
        "```{fk:auto-class} Square\n```",
        "```{fk:auto-group} figures\n```",
    ] {
        let mut geo = geo();
        geo["docs"] = json!(format!("Figures:\n\n{place}"));
        let out = run(json!([geo]), &[("a.md", "```{fk:auto-module} geo\n```\n")]).await;
        assert_eq!(warnings(&out), Vec::<String>::new());
        assert_eq!(
            shown(page(&out, "a.md")),
            ["geo", "geo.shapes.Square", "geo.shapes.Square.area"],
            "{place}"
        );
    }
}

#[tokio::test]
async fn groups_and_copies_take_the_names() {
    let mut top = geo();
    top["members"].as_array_mut().unwrap().push(json!({
        "kind": "function", "path": ["geo", "f"], "docs": "@copydoc geo.Square.area",
    }));
    let out = build_run(
        &[(
            "a.md",
            "```{fk:auto-group} g\n```\n\n```{fk:auto-function} geo.f\n```\n",
        )],
        json!({"items": [top], "doc_style": "doxygen", "groups": {"g": ["geo.Squ*"]}}),
    )
    .await;
    assert_eq!(warnings(&out), Vec::<String>::new());
    let doc = page(&out, "a.md");
    assert_eq!(
        shown(doc),
        ["geo.shapes.Square", "geo.shapes.Square.area", "geo.f"]
    );
    assert!(
        plain_text(std::slice::from_ref(shown_block(doc, &["geo", "f"]))).contains("Its area.")
    );
}

/// Of something not extracted, there is only the note.
#[tokio::test]
async fn a_reexport_from_elsewhere_is_a_note() {
    let top = module(
        &["geo"],
        vec![reexport(&["geo", "Path"], &["pathlib", "Path"])],
    );
    for place in [
        "```{fk:auto-module} geo\n```\n",
        "```{fk:auto-class} geo.Path\n```\n",
    ] {
        let out = run(json!([top]), &[("a.md", place)]).await;
        assert_eq!(warnings(&out), Vec::<String>::new());
        let text = plain_text(&page(&out, "a.md").children);
        assert!(text.contains("Re-export of pathlib.Path."), "{text}");
        assert!(link_targets(&out).iter().any(|(n, _, _)| n == "geo.Path"));
    }
}

/// Modules that re-export each other, and themselves.
#[tokio::test]
async fn reexports_in_circles() {
    let items = json!([
        module(
            &["a"],
            vec![
                reexport(&["a", "b"], &["b"]),
                reexport(&["a", "x"], &["b", "x"]),
                reexport(&["a", "me"], &["a"]),
                json!({"kind": "function", "path": ["a", "f"], "docs": "F."}),
            ]
        ),
        module(
            &["b"],
            vec![
                reexport(&["b", "a"], &["a"]),
                reexport(&["b", "x"], &["a", "x"]),
            ]
        ),
    ]);
    let refs = "{fk:func}`b.a.f` {fk:func}`a.b.a.f`\n\n```{fk:auto-module} a\n```\n\n```{fk:auto-module} b\n```\n";
    let out = run(items, &[("a.md", refs)]).await;
    assert_eq!(
        links(&page(&out, "a.md").children)[..2],
        ["#fk.a.f", "#fk.a.f"]
    );
}
