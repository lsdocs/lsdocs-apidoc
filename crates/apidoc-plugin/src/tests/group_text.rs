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

/// The ids and labels on a page.
fn ids(document: &Document) -> Vec<String> {
    let of = |n: &Node| match n {
        Node::ObjectTarget(t) => Some(t.id.clone()),
        Node::Anchor(a) => Some(a.id.clone()),
        _ => None,
    };
    document.descendants().filter_map(of).collect()
}

/// Which text a group shows depends on where the directive is: each is on
/// its own, its ids and problems too.
#[tokio::test]
async fn different_texts_of_a_group() {
    let text = |name: &str| {
        format!(
            "({name})=\n\n{name}.\n\n```{{fk:function}} gone_{name}()\n```\n\n\
             ```{{fk:auto-function}} nope_{name}\n```\n"
        )
    };
    let mut options = options(json!([
        io("src/a.fk", None, Some(&text("a"))),
        io("src/pkg.fk", None, Some(&text("p"))),
    ]));
    options["items"][0]["docs"] = json!(group("io", ""));
    let module = "```{fk:auto-module} pkg\n```\n";
    let both = format!("{}\n{module}", group("io", ""));
    for (pages, sources) in [
        (
            vec![("a.md", group("io", "")), ("b.md", module.to_owned())],
            ["a.md", "b.md"],
        ),
        (vec![("a.md", both)], ["a.md", "a.md"]),
    ] {
        let pages: Vec<(&str, &str)> = pages.iter().map(|(s, t)| (*s, t.as_str())).collect();
        let out = build_run(&pages, options.clone()).await;
        for (name, source) in ["a", "p"].into_iter().zip(sources) {
            let found = ids(page(&out, source));
            for id in [name.to_owned(), format!("fk.gone_{name}")] {
                let times = found.iter().filter(|i| **i == id).count();
                assert_eq!(times, 1, "{id} on {source}: {found:?}");
            }
            let found = warnings(&out);
            let of_it = found.iter().filter(|w| w.contains(&format!("nope_{name}")));
            assert_eq!(of_it.count(), 1, "{name}: {found:?}");
        }
    }
}

/// The text in the doc comment of an item that is shown again further down.
#[tokio::test]
async fn in_a_comment_shown_first_without_ids() {
    let options = json!({
        "items": [{"kind": "module", "path": ["pkg"], "members": [
            {"kind": "class", "path": ["pkg", "C"], "groups": ["cls"], "docs": group("io", ""),
             "members": [{"kind": "function", "path": ["pkg", "C", "read"], "groups": ["io"]}]},
        ]}],
        "group_docs": [io("src/a.fk", None, Some("(lab)=\n\n```{fk:function} gone()\n```\n"))],
    });
    let md = format!("{}\n```{{fk:auto-class}} pkg.C\n```\n", group("cls", ""));
    let out = build_run(&[("a.md", &md)], options).await;
    let found = ids(page(&out, "a.md"));
    for id in ["lab", "fk.pkg.C"] {
        assert_eq!(
            found.iter().filter(|i| *i == id).count(),
            1,
            "{id}: {found:?}"
        );
    }
    assert!(found.iter().any(|i| i.ends_with("gone")), "{found:?}");
}

/// A text of several domains is one text, and one of each domain is not.
#[tokio::test]
async fn texts_of_domains() {
    let items = json!([
        {"kind": "function", "domain": "c", "path": ["add"], "groups": ["io"]},
        {"kind": "function", "domain": "tl", "path": ["sub"], "groups": ["io"]},
    ]);
    let c = "```{c:auto-group} io\n```\n";
    let tl = "```{tl:auto-group} io\n```\n";
    let shared = json!([{"name": "io", "docs": "(lab)=\n\nText.",
        "location": {"file": "src/a.h", "line": 1}}]);
    let options = json!({"items": items, "group_docs": shared});
    let out = build_family(&[("a.md", c), ("b.md", tl)], options).await;
    assert_eq!(ids(page(&out, "a.md")), ["lab", "c.add"]);
    assert_eq!(ids(page(&out, "b.md")), ["tl.sub"]);

    let each = json!([
        {"name": "io", "domain": "c", "docs": "(one)=\n\nC."},
        {"name": "io", "domain": "tl", "docs": "(two)=\n\nTL."},
    ]);
    let options = json!({"items": items, "group_docs": each});
    let out = build_family(&[("a.md", &format!("{c}\n{tl}"))], options).await;
    assert_eq!(ids(page(&out, "a.md")), ["one", "c.add", "two", "tl.sub"]);

    // Nor is it shown in itself for another domain.
    let both = json!([{"name": "io", "docs": format!("Text.\n\n{c}\n{tl}")}]);
    let options = json!({"items": items, "group_docs": both});
    let out = build_family(&[("a.md", c)], options).await;
    let shown = outline(&page(&out, "a.md").children);
    assert_eq!(shown, ["Text.", "[add]", "[sub]", "[add]"]);
}

/// The members a text in a doc comment places are not listed after it.
#[tokio::test]
async fn members_placed_by_a_text() {
    let docs = "First:\n\n```{fk:auto-function} pkg.other\n```\n\n```{fk:auto-group} net\n```\n";
    let mut net = io("src/pkg.fk", Some("Net"), None);
    net["name"] = json!("net");
    let mut options = options(json!([io("src/pkg.fk", None, Some(docs)), net]));
    options["items"][0]["docs"] = json!(group("io", ""));
    options["items"][0]["members"]
        .as_array_mut()
        .unwrap()
        .push(json!({"kind": "function", "path": ["pkg", "send"], "groups": ["net"]}));
    let out = build_run(&[("a.md", "```{fk:auto-module} pkg\n```\n")], options).await;
    let Node::Custom(module) = &page(&out, "a.md").children[0] else {
        panic!()
    };
    assert_eq!(
        outline(&module.children)[2..],
        [
            "First:",
            "[pkg.other]",
            "Net",
            "[pkg.send]",
            "[pkg.read]",
            "[pkg.write]"
        ]
    );
    assert_eq!(warnings(&out), [""; 0]);
}

/// In a text, what its own file says of another group comes first.
#[tokio::test]
async fn in_a_text_its_file_wins() {
    let of_net = |file: &str, title: &str| {
        let mut net = io(file, Some(title), None);
        net["name"] = json!("net");
        net
    };
    let mut options = options(json!([
        io("src/z.fk", None, Some(&group("net", ""))),
        of_net("src/a.fk", "A"),
        of_net("src/z.fk", "Z"),
    ]));
    options["items"][0]["members"][2]["groups"] = json!(["net"]);
    let out = build_run(&[("a.md", &group("io", ""))], options).await;
    let shown = outline(&page(&out, "a.md").children);
    assert_eq!(shown[..2], ["Z", "[pkg.other]"]);
}

#[tokio::test]
async fn paths_are_ordered_however_written() {
    let described = json!([
        io("./z/a.fk", Some("Z"), None),
        io("a\\b.fk", Some("Later"), None),
        io("a/./a.fk", Some("A"), None),
    ]);
    let out = build_run(&[("a.md", &group("io", ""))], options(described)).await;
    assert_eq!(outline(&page(&out, "a.md").children)[0], "A");
}

/// A group of groups has no items of its own.
#[tokio::test]
async fn a_text_without_items() {
    let mut all = io("src/a.fk", Some("All"), Some(&group("io", "")));
    all["name"] = json!("all");
    let options = options(json!([all]));
    let md = group("all", ":with-summary:");
    let out = build_run(&[("a.md", &md)], options.clone()).await;
    let shown = outline(&page(&out, "a.md").children);
    assert_eq!(shown, ["All", "[pkg.read]", "[pkg.write]"]);
    assert_eq!(warnings(&out), [""; 0]);

    // With nothing to show, it is a mistake.
    let out = build_run(&[("a.md", &group("all", ":no-text:"))], options).await;
    assert_eq!(warnings(&out).len(), 1);
}

/// Of a group two files describe, a comment shows what its own file says.
#[tokio::test]
async fn a_comment_from_another_file_shows_its_group() {
    for (docs_file, shown, other) in [(None, "a", "z"), (Some("src/z.fk"), "z", "a")] {
        let mut items = items();
        let one = &mut items[0]["members"][2];
        one["docs"] = json!(group("io", ""));
        one["location"] = json!({"file": "src/a.fk", "line": 1});
        one["docs_file"] = json!(docs_file);
        let each = json!([
            io("src/a.fk", None, Some("(a)=\n\nA.")),
            io("src/z.fk", None, Some("(z)=\n\nZ.")),
        ]);
        let options = json!({"items": items, "group_docs": each});
        let page_text = "```{fk:auto-function} pkg.other\n```\n";
        let out = build_run(&[("a.md", page_text)], options).await;
        let found = ids(page(&out, "a.md"));
        assert!(found.iter().any(|id| id == shown), "{found:?}");
        assert!(!found.iter().any(|id| id == other), "{found:?}");
    }
}
