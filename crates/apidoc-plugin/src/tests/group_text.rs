//! The title and text of a group, before the items `auto-group` places.

#![allow(clippy::unwrap_used, clippy::panic)]

use lsdocs_plugin_sdk::doctree::{Document, Node, plain_text};
use lsdocs_plugin_sdk::testing::TestRun;
use serde_json::{Value, json};

use super::{build_family, build_run, find, links, lint};

/// `pkg` with `read` and `write` in the group `io`, and `other`.
fn items() -> Value {
    json!([{"kind": "module", "path": ["pkg"], "location": {"file": "src/pkg.fk", "line": 1},
    "members": [
        {"kind": "function", "path": ["pkg", "read"], "docs": "Reads.", "groups": ["io"]},
        {"kind": "function", "path": ["pkg", "write"], "docs": "Writes.", "groups": ["io"]},
        {"kind": "function", "path": ["pkg", "other"], "docs": "Other."},
    ]}])
}

/// The description of `io` with `title` and `docs` in `file`.
fn io(file: &str, title: Option<&str>, docs: Option<&str>) -> Value {
    json!({"name": "io", "title": title, "docs": docs, "location": {"file": file, "line": 3}})
}

fn options(described: Value) -> Value {
    json!({"items": items(), "group_docs": described})
}

fn group(name: &str, option: &str) -> String {
    format!("```{{fk:auto-group}} {name}\n{option}\n```\n")
}

fn page<'a>(out: &'a TestRun, source: &str) -> &'a Document {
    let found = out.documents.iter().find(|(d, _)| d.source == source);
    &found.unwrap().0
}

/// What is at the top of `nodes`: `[path]` for a placed item, else its text.
fn outline(nodes: &[Node]) -> Vec<String> {
    let text = |n: &Node| match n {
        Node::Custom(c) if c.kind == "api-item" => {
            let path: Vec<String> = serde_json::from_value(c.attrs["scope"].clone()).unwrap();
            format!("[{}]", path.join("."))
        }
        Node::Custom(c) => panic!("{} is left", c.kind),
        n => plain_text(n.children()),
    };
    nodes.iter().map(text).collect()
}

fn warnings(out: &TestRun) -> Vec<String> {
    let of_pages = out.documents.iter().flat_map(|(_, d)| d);
    let all = out.project_diagnostics.iter().chain(of_pages);
    all.map(|d| d.message.clone()).collect()
}

#[tokio::test]
async fn title_and_text_come_first() {
    let described = json!([io(
        "src/a.fk",
        Some("Input and output"),
        Some("Reads *and* writes.\n\nBoth.")
    )]);
    let out = build_run(&[("a.md", &group("io", ""))], options(described)).await;
    let a = page(&out, "a.md");
    assert_eq!(
        outline(&a.children),
        [
            "Input and output",
            "Reads and writes.",
            "Both.",
            "[pkg.read]",
            "[pkg.write]"
        ]
    );
    let Node::Paragraph(title) = &a.children[0] else {
        panic!("{a:?}")
    };
    assert!(matches!(title.children[..], [Node::Strong(_)]));
    assert_eq!(warnings(&out), [""; 0]);
}

#[tokio::test]
async fn either_may_be_missing() {
    for (title, docs, first) in [
        (Some("IO"), None, "IO"),
        (None, Some("Text."), "Text."),
        (Some(" "), Some("Text."), "Text."),
    ] {
        let described = json!([io("src/a.fk", title, docs)]);
        let out = build_run(&[("a.md", &group("io", ""))], options(described)).await;
        assert_eq!(
            outline(&page(&out, "a.md").children)[..2],
            [first, "[pkg.read]"]
        );
    }
}

#[tokio::test]
async fn no_text_leaves_both_out() {
    let described = json!([io("src/a.fk", Some("IO"), Some("Text."))]);
    let shown = async |option: &str, defaults: Value| {
        let mut options = options(described.clone());
        options["auto_directive_defaults"] = defaults;
        let out = build_run(&[("a.md", &group("io", option))], options).await;
        assert_eq!(warnings(&out), [""; 0]);
        outline(&page(&out, "a.md").children).len()
    };
    assert_eq!(shown("", json!({})).await, 4);
    assert_eq!(shown(":no-text:", json!({})).await, 2);
    assert_eq!(shown("", json!({"no-text": true})).await, 2);
    assert_eq!(shown("", json!({"fk": {"no-text": true}})).await, 2);
    assert_eq!(shown(":with-text:", json!({"no-text": true})).await, 4);
}

#[tokio::test]
async fn before_the_summary() {
    let described = json!([io("src/a.fk", Some("IO"), Some("Text."))]);
    let out = build_run(
        &[("a.md", &group("io", ":with-summary:"))],
        options(described),
    )
    .await;
    let shown = outline(&page(&out, "a.md").children);
    assert_eq!(shown[..3], ["IO", "Text.", "Functions"]);
}

/// Of several, the first by path that has one, for the title and the text.
#[tokio::test]
async fn the_first_file_wins() {
    let described = json!([
        io("src/b.fk", Some("B"), Some("In b.")),
        io("src/a.fk", None, Some("In a.")),
        io("src/B.fk", Some("Upper"), None),
        io("src/B.fk", Some("Later"), None),
    ]);
    let out = build_run(&[("a.md", &group("io", ""))], options(described)).await;
    assert_eq!(
        outline(&page(&out, "a.md").children)[..2],
        ["Upper", "In a."]
    );
}

/// In a doc comment, those of its own file come first.
#[tokio::test]
async fn in_a_doc_comment_its_file_wins() {
    let mut options = options(json!([
        io("src/a.fk", Some("A"), Some("In a.")),
        io("src/pkg.fk", Some("Own"), None),
    ]));
    options["items"][0]["docs"] = json!(group("io", ""));
    let md = "```{fk:auto-module} pkg\n```\n";
    let out = build_run(&[("a.md", md)], options).await;
    let Node::Custom(module) = &page(&out, "a.md").children[0] else {
        panic!()
    };
    let shown = outline(&module.children);
    assert_eq!(
        shown[2..],
        ["Own", "In a.", "[pkg.read]", "[pkg.write]", "[pkg.other]"]
    );
    assert_eq!(warnings(&out), [""; 0]);
}

#[tokio::test]
async fn references_in_the_text() {
    let mut described = io(
        "src/a.fk",
        None,
        Some("See {fk:func}`pkg.read` and {fk:func}`write`."),
    );
    described["scope"] = json!(["pkg"]);
    let out = build_run(&[("a.md", &group("io", ""))], options(json!([described]))).await;
    assert_eq!(
        links(&page(&out, "a.md").children[..1]),
        ["pkg.read() -> #fk.pkg.read", "write() -> #fk.pkg.write"]
    );
    assert_eq!(warnings(&out), [""; 0]);
}

/// Problems are at their place in the source, on one page only.
#[tokio::test]
async fn problems_have_a_place() {
    let docs = "Use see:fk:func:`pkg.read` here.";
    let mut described = io("src/a.fk", None, Some(docs));
    described["docs_map"] = json!(lsdocs_apidoc::docs_map_of_lines(docs, &[42]));
    let mut options = options(json!([described]));
    options["doc_format"] = json!("rst");
    let one = group("io", "");
    let out = build_run(&[("a.md", &one), ("b.md", &one)], options).await;
    let found = lint(&out);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].1.ends_with("src/a.fk"), "{found:?}");
    assert_eq!(found[0].2, 42 + 7);

    let docs = "```{fk:auto-function} pkg.nope\n```";
    let mut described = io("src/a.fk", None, Some(docs));
    described["docs_map"] = json!(lsdocs_apidoc::docs_map_of_lines(docs, &[42, 80]));
    let out = build_run(
        &[("a.md", &one), ("b.md", &one)],
        self::options(json!([described])),
    )
    .await;
    let of_pages: Vec<_> = out.documents.iter().flat_map(|(_, d)| d).collect();
    assert_eq!(of_pages.len(), 1, "{of_pages:?}");
    assert!(of_pages[0].source.as_deref().unwrap().ends_with("a.fk"));
    assert_eq!(of_pages[0].span.unwrap().start, 42);
}

/// The syntax of its file.
#[tokio::test]
async fn read_as_its_file_says() {
    let mut options = options(json!([io("src/old/a.fk", None, Some("The ``x``."))]));
    options["doc_format"] = json!("rst");
    let out = build_run(&[("a.md", &group("io", ""))], options).await;
    let shown = page(&out, "a.md").children[0].children();
    assert!(
        shown
            .iter()
            .any(|n| matches!(n, Node::InlineCode(c) if c.value == "x"))
    );
}

/// What the text places is placed there, and a group in its own text shows
/// no text again.
#[tokio::test]
async fn directives_in_the_text() {
    let docs = "First:\n\n```{fk:auto-function} pkg.other\n```\n\n```{fk:auto-group} io\n```\n";
    let options = options(json!([io("src/a.fk", Some("IO"), Some(docs))]));
    let out = build_run(&[("a.md", &group("io", ""))], options).await;
    let a = page(&out, "a.md");
    assert_eq!(
        outline(&a.children),
        [
            "IO",
            "First:",
            "[pkg.other]",
            "[pkg.read]",
            "[pkg.write]",
            "[pkg.read]",
            "[pkg.write]"
        ]
    );
    find(a, "fk.pkg.other");
    assert_eq!(warnings(&out), [""; 0]);
}

/// An item a text describes by hand is a link target.
#[tokio::test]
async fn descriptions_in_the_text() {
    let docs = "```{fk:function} gone()\n```\n";
    let options = options(json!([io("src/a.fk", None, Some(docs))]));
    let md = format!("{{fk:func}}`gone`\n\n{}", group("io", ""));
    let out = build_run(&[("a.md", &md)], options).await;
    assert_eq!(links(&page(&out, "a.md").children)[0], "gone() -> #fk.gone");
    assert_eq!(warnings(&out), [""; 0]);
}

/// Headings are in the section the directive is in, with their label where
/// the text is shown first.
#[tokio::test]
async fn headings_in_the_text() {
    let docs = "(files)=\n# Files\n\nText.";
    let options = options(json!([io("src/a.fk", None, Some(docs))]));
    let md = format!(
        "# Page\n\n## IO\n\n{}\n{}",
        group("io", ""),
        group("io", "")
    );
    let out = build_run(&[("a.md", &md), ("b.md", &group("io", ""))], options).await;
    let found = |source: &str| -> Vec<String> {
        let nodes = page(&out, source).descendants();
        let found = nodes.filter_map(|n| match n {
            Node::Heading(h) if plain_text(&h.children) == "Files" => Some(h.level.to_string()),
            Node::ObjectTarget(t) if t.domain == "std" => Some(t.id.clone()),
            Node::Anchor(a) => Some(a.id.clone()),
            _ => None,
        });
        found.collect()
    };
    assert_eq!(found("a.md"), ["3", "files", "3"]);
    assert_eq!(found("b.md"), ["1"]);
}

/// The text without what tags it, and with a preset of the directive.
#[tokio::test]
async fn tags_and_presets() {
    let docs = "Reads ``a``.\n\n:group: more";
    let options = options(json!([io("src/a.fk", None, Some(docs))]));
    let out = build_run(
        &[("a.md", &group("io", ":dialect-preset: sphinx"))],
        options,
    )
    .await;
    let shown = outline(&page(&out, "a.md").children);
    assert_eq!(shown, ["Reads a.", "[pkg.read]", "[pkg.write]"]);
}

/// A description that names no domain is of every one of the family.
#[tokio::test]
async fn domains_of_a_family() {
    let items = json!([
        {"kind": "function", "domain": "c", "path": ["add"], "groups": ["io"]},
        {"kind": "function", "domain": "tl", "path": ["sub"], "groups": ["io"]},
    ]);
    let of = |domain: Value| json!([{"name": "io", "domain": domain, "docs": "Text."}]);
    let md = "```{c:auto-group} io\n```\n\n```{tl:auto-group} io\n```\n";
    for (domain, expected) in [
        (Value::Null, vec!["Text.", "[add]", "Text.", "[sub]"]),
        (json!("tl"), vec!["[add]", "Text.", "[sub]"]),
    ] {
        let options = json!({"items": items, "group_docs": of(domain)});
        let out = build_family(&[("a.md", md)], options).await;
        assert_eq!(outline(&page(&out, "a.md").children), expected);
    }
}
