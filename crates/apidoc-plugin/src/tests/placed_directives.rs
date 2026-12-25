//! The domain's directives written inside a placed doc comment.

#![allow(clippy::unwrap_used, clippy::panic)]

use lsdocs_plugin_sdk::doctree::Node;
use serde_json::{Value, json};

use super::{block, build_run, codes, find, link_targets, links, shown_block};

/// The module `pkg`, its doc comment `docs`, with a function `helper`.
fn pkg_with(docs: &str) -> Value {
    json!([{
        "kind": "module",
        "path": ["pkg"],
        "docs": docs,
        "members": [{"kind": "function", "path": ["pkg", "helper"]}]
    }])
}

const EXTRA: &str = "The package.\n\n```{fk:function} extra(x)\nMore.\n```\n";
const PLACE_PKG: &str = "```{fk:auto-module} pkg\n:no-members:\n```\n";

#[tokio::test]
async fn directive_in_placed_doc_comment_expands() {
    let out = build_run(
        &[("guide.md", PLACE_PKG)],
        json!({"items": pkg_with(EXTRA)}),
    )
    .await;
    let (guide, diagnostics) = &out.documents[0];
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert!(matches!(find(guide, "fk.pkg.extra"), Node::ObjectTarget(_)));
    assert_eq!(codes(block(guide, "fk.pkg")), ["module pkg", "extra(x)"]);
}

#[tokio::test]
async fn directive_in_doc_comment_is_a_link_target_elsewhere() {
    let out = build_run(
        &[
            ("guide.md", PLACE_PKG),
            ("other.md", "See {fk:func}`pkg.extra`.\n"),
        ],
        json!({"items": pkg_with(EXTRA)}),
    )
    .await;
    let (other, _) = out
        .documents
        .iter()
        .find(|(d, _)| d.source == "other.md")
        .unwrap();
    assert_eq!(
        links(&other.children),
        ["pkg.extra() -> guide.md#fk.pkg.extra"]
    );
}

#[tokio::test]
async fn nested_auto_in_doc_comment_is_placed() {
    let docs = "The package.\n\n```{fk:auto-function} helper\n```\n";
    let out = build_run(&[("guide.md", PLACE_PKG)], json!({"items": pkg_with(docs)})).await;
    let (guide, diagnostics) = &out.documents[0];
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    block(guide, "fk.pkg.helper");
    let targets: Vec<(String, String)> = link_targets(&out)
        .into_iter()
        .map(|(name, page, _)| (name, page))
        .collect();
    assert!(
        targets.contains(&("pkg.helper".to_owned(), "guide.md".to_owned())),
        "{targets:?}"
    );
}

#[tokio::test]
async fn doc_comment_placing_itself_warns_once() {
    let docs = "Loops.\n\n```{fk:auto-module} pkg\n:no-members:\n```\n";
    let out = build_run(&[("guide.md", PLACE_PKG)], json!({"items": pkg_with(docs)})).await;
    let warnings: Vec<&str> = out
        .project_diagnostics
        .iter()
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(
        warnings,
        ["`fk:auto-module`: `pkg` is already placed on `guide.md`"]
    );
    // Shown once, not inside itself.
    let blocks = out.documents[0]
        .0
        .descendants()
        .filter(|n| matches!(n, Node::ObjectTarget(t) if t.id == "fk.pkg"))
        .count();
    assert_eq!(blocks, 1);
}

#[tokio::test]
async fn nested_auto_on_a_second_placing_page_has_docs() {
    let items = json!([{
        "kind": "module",
        "path": ["pkg"],
        "docs": "The package.\n\n```{fk:auto-function} helper\n```\n",
        "members": [{"kind": "function", "path": ["pkg", "helper"], "docs": "Helps."}]
    }]);
    let out = build_run(
        &[("a.md", PLACE_PKG), ("b.md", PLACE_PKG)],
        json!({"items": items}),
    )
    .await;
    let (b, _) = out
        .documents
        .iter()
        .find(|(d, _)| d.source == "b.md")
        .unwrap();
    let text =
        lsdocs_plugin_sdk::doctree::plain_text(shown_block(b, &["pkg", "helper"]).children());
    assert!(text.contains("Helps."), "{text}");
}

/// `source`, the file `src/pkg.fk`, whose lines from the second are the doc
/// comment of `pkg` after `# `.
fn pkg_in(source: &str) -> Value {
    let mut at = Vec::new();
    let mut docs = Vec::new();
    let mut start = 0;
    for line in source.split_inclusive('\n') {
        if let Some(text) = line.strip_prefix("# ") {
            docs.push(text.trim_end_matches('\n'));
            at.push(u32::try_from(start + 2).unwrap());
        }
        start += line.len();
    }
    let docs = docs.join("\n");
    let mut items = pkg_with(&docs);
    items[0]["docs_map"] = json!(lsdocs_apidoc::docs_map_of_lines(&docs, &at));
    items[0]["location"] = json!({"file": "src/pkg.fk", "line": 1});
    items
}

/// The warnings of `out` with `message`: their file, and the text of
/// `source` they are at.
fn warnings_at<'s>(
    out: &lsdocs_plugin_sdk::testing::TestRun,
    message: &str,
    source: &'s str,
) -> Vec<(String, &'s str)> {
    out.documents
        .iter()
        .flat_map(|(_, d)| d)
        .chain(&out.project_diagnostics)
        .filter(|d| d.message.contains(message))
        .map(|d| {
            let span = d.span.unwrap_or_else(|| panic!("no span: {d:?}"));
            let file = d.source.clone().unwrap_or_default();
            (file, &source[span.start as usize..span.end as usize])
        })
        .collect()
}

#[tokio::test]
async fn warnings_in_a_doc_comment_point_into_its_file() {
    let source = "fk pkg\n# The package.\n# \n# ```{fk:auto-function} nothing\n# ```\n# \n# ```{fk:function} (x)\n# ```\n# \n# ```{fk:auto-function} helper\n# ```\n";
    let page = format!("```{{fk:auto-function}} pkg.helper\n```\n\n{PLACE_PKG}");
    let out = build_run(&[("guide.md", &page)], json!({"items": pkg_in(source)})).await;
    for (message, directive) in [
        (
            "no item named \"nothing\"",
            "```{fk:auto-function} nothing\n# ```",
        ),
        ("cannot read the signature", "```{fk:function} (x)\n# ```"),
        ("already placed on", "```{fk:auto-function} helper\n# ```"),
    ] {
        let found = warnings_at(&out, message, source);
        assert_eq!(found.len(), 1, "{message}: {out:?}");
        assert!(found[0].0.ends_with("src/pkg.fk"), "{found:?}");
        assert_eq!(found[0].1.trim_end(), directive);
    }
}

#[tokio::test]
async fn ambiguous_reference_in_a_doc_comment_points_into_its_file() {
    let source = "fk pkg\n# See {fk:func}`run` here.\n";
    let mut items = pkg_in(source);
    items[0]["members"] = json!([
        {"kind": "class", "path": ["pkg", "A"], "members": [{"kind": "method", "path": ["pkg", "A", "run"]}]},
        {"kind": "class", "path": ["pkg", "B"], "members": [{"kind": "method", "path": ["pkg", "B", "run"]}]},
    ]);
    let page = "```{fk:auto-module} pkg\n```\n";
    let out = build_run(&[("guide.md", page)], json!({"items": items})).await;
    let found = warnings_at(&out, "more than one target", source);
    assert_eq!(found.len(), 1, "{out:?}");
    assert!(found[0].0.ends_with("src/pkg.fk"), "{found:?}");
    assert_eq!(found[0].1, "{fk:func}`run`");
}

#[tokio::test]
async fn warning_in_an_unlocated_doc_comment_has_no_span() {
    let docs = "The package.\n\n```{fk:auto-function} nothing\n```\n";
    let out = build_run(&[("guide.md", PLACE_PKG)], json!({"items": pkg_with(docs)})).await;
    let (_, diagnostics) = &out.documents[0];
    let miss: Vec<_> = diagnostics
        .iter()
        .filter(|d| d.message.contains("no item named"))
        .collect();
    assert_eq!(miss.len(), 1, "{diagnostics:?}");
    assert_eq!((miss[0].span, &miss[0].source), (None, &None));
}

#[tokio::test]
async fn placed_nodes_point_at_their_directive() {
    // A later hook's warning about a doc comment's node is on the page
    // where the item is placed, not at the doc comment's own offsets.
    let docs = "The package, at some length.\n\nSee {fk:func}`missing` and [this](x.md).\n";
    let guide = format!("# Guide\n\n{PLACE_PKG}");
    let out = build_run(&[("guide.md", &guide)], json!({"items": pkg_with(docs)})).await;
    let (guide_doc, _) = &out.documents[0];
    let mut seen = 0;
    for node in guide_doc.descendants() {
        if matches!(node, Node::PendingReference(_) | Node::Link(_)) {
            let span = node.span().unwrap();
            let at = &guide[span.start as usize..span.end as usize];
            assert!(at.starts_with("```{fk:auto-module} pkg"), "{at:?}");
            seen += 1;
        }
    }
    assert_eq!(seen, 2, "{guide_doc:#?}");
}

/// Items of one name are each in their own file.
#[tokio::test]
async fn warning_is_in_the_file_of_the_item_shown() {
    let source = "fk pkg\n# ```{fk:auto-function} nothing\n# ```\n";
    let mut items = pkg_in(source);
    items.as_array_mut().unwrap().push(json!({
        "kind": "function",
        "path": ["pkg"],
        "docs": "Other.",
        "location": {"file": "src/other.fk", "line": 1},
    }));
    let out = build_run(&[("guide.md", PLACE_PKG)], json!({"items": items})).await;
    let found = warnings_at(&out, "no item named", source);
    assert_eq!(found.len(), 1, "{out:?}");
    assert!(found[0].0.ends_with("src/pkg.fk"), "{found:?}");
}

/// However often the doc comment is shown, on one page or many.
#[tokio::test]
async fn warnings_in_a_doc_comment_are_reported_once() {
    let source = "fk pkg\n# ```{fk:auto-function} nothing\n# ```\n# \n# ```{fk:function} (x)\n# ```\n# \n# ```{fk:auto-function} helper\n# ```\n";
    let twice = format!("{PLACE_PKG}\n{PLACE_PKG}");
    let out = build_run(
        &[("a.md", &twice), ("b.md", PLACE_PKG)],
        json!({"items": pkg_in(source)}),
    )
    .await;
    for message in ["no item named \"nothing\"", "cannot read the signature"] {
        assert_eq!(
            warnings_at(&out, message, source).len(),
            1,
            "{message}: {out:?}"
        );
    }
    let placed: Vec<_> = out
        .project_diagnostics
        .iter()
        .filter(|d| d.message.contains("already placed"))
        .map(|d| d.source.as_deref().unwrap())
        .collect();
    assert_eq!(placed, ["a.md", "b.md"]);
}

/// Each node of `document` that `wanted` takes, as its file and the text it
/// is at there; `files` are those of the project, `/`-separated.
fn places<'s>(
    document: &lsdocs_plugin_sdk::doctree::Document,
    files: &[(&'static str, &'s str)],
    wanted: impl Fn(&Node) -> bool,
) -> Vec<(&'static str, &'s str)> {
    document
        .descendants()
        .filter(|n| wanted(n))
        .map(|node| {
            let span = node.span().unwrap_or_else(|| panic!("no span: {node:?}"));
            let file = document.source_of(span).unwrap();
            assert!(!file.contains('\\'), "{file}");
            let (name, text) = files.iter().find(|(f, _)| file.ends_with(f)).unwrap();
            (*name, &text[span.start as usize..span.end as usize])
        })
        .collect()
}

/// So a later hook's warning about one is in the file to change.
#[tokio::test]
async fn placed_nodes_point_into_their_file() {
    let source = "fk pkg\n# See {fk:func}`missing` and [this](x.md).\n# \n# ```{fk:auto-function} helper\n# ```\n";
    let helper = "fk helper\n# As {fk:func}`nowhere`.\n";
    let mut items = pkg_in(source);
    let docs = "As {fk:func}`nowhere`.";
    let function = &mut items[0]["members"][0];
    function["docs"] = json!(docs);
    function["docs_map"] = json!(lsdocs_apidoc::docs_map_of_lines(docs, &[12]));
    function["location"] = json!({"file": "src/helper.fk", "line": 1});
    let guide = format!("# Guide\n\n{PLACE_PKG}");
    let summary = "```{fk:auto-module} pkg\n:with-summary:\n:no-members:\n```\n";
    let out = build_run(
        &[("a.md", &guide), ("b.md", summary)],
        json!({"items": items}),
    )
    .await;
    let (a, b) = (&out.documents[0].0, &out.documents[1].0);
    assert_eq!(a.sources.len(), 2, "{:?}", a.sources);

    let files = [
        ("a.md", guide.as_str()),
        ("b.md", summary),
        ("src/pkg.fk", source),
        ("src/helper.fk", helper),
    ];
    let reference = |n: &Node| matches!(n, Node::PendingReference(_));
    let expected = [
        ("src/pkg.fk", "{fk:func}`missing`"),
        ("src/helper.fk", "{fk:func}`nowhere`"),
    ];
    assert_eq!(places(a, &files, reference), expected);
    // On every page that shows them.
    assert_eq!(places(b, &files, reference), expected);
    let link = |n: &Node| matches!(n, Node::Link(l) if l.url == "x.md");
    assert_eq!(places(a, &files, link), [("src/pkg.fk", "[this](x.md)")]);

    // What the plugin wrote is at the directive that placed it, in the doc
    // comment for `helper`.
    let signature = |n: &Node| matches!(n, Node::CodeBlock(_));
    let found = places(a, &files, signature);
    let found: Vec<_> = found
        .iter()
        .map(|(f, text)| (*f, text.trim_end()))
        .collect();
    assert_eq!(
        found,
        [
            ("a.md", PLACE_PKG.trim_end()),
            ("src/pkg.fk", "```{fk:auto-function} helper\n# ```"),
        ]
    );
    // A node the parser gave no place is where the one around it is.
    let text = |n: &Node| matches!(n, Node::Text(t) if t.value.contains("See"));
    let [(file, at)] = places(a, &files, text)[..] else {
        panic!("{a:?}");
    };
    assert_eq!(file, "src/pkg.fk");
    assert!(at.starts_with("See "), "{at}");
}

/// Directives of another domain in a doc comment, which are expanded after
/// it is placed: theirs, too, are places in its file.
#[tokio::test]
async fn placed_nodes_of_another_domain() {
    let app =
        "app\n# ```{c:auto-function} nope\n# ```\n# \n# ```{c:auto-function} lib.add\n# ```\n";
    let lib = "add\n# As {c:func}`nowhere`.\n";
    let located = |file: &str, source: &str, mut item: Value| {
        let from = &pkg_in(source)[0];
        item["docs"] = from["docs"].clone();
        item["docs_map"] = from["docs_map"].clone();
        item["location"] = json!({"file": file, "line": 1});
        item
    };
    let add = json!({"kind": "function", "path": ["lib", "add"]});
    let items = json!([
        located("src/app.tl", app, json!({"kind": "module", "path": ["app"], "domain": "tl"})),
        {"kind": "module", "path": ["lib"], "domain": "c",
         "members": [located("src/lib.h", lib, add)]},
    ]);
    let once = "```{tl:auto-module} app\n```\n";
    let twice = format!("{once}\n{once}");
    let out =
        super::build_family(&[("a.md", &twice), ("b.md", once)], json!({"items": items})).await;

    let found = warnings_at(&out, "no item named", app);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].0.ends_with("src/app.tl"), "{found:?}");
    let reference = |n: &Node| matches!(n, Node::PendingReference(_));
    let files = [("src/app.tl", app), ("src/lib.h", lib)];
    let expected = ("src/lib.h", "{c:func}`nowhere`");
    assert_eq!(
        places(&out.documents[0].0, &files, reference),
        [expected; 2]
    );
    assert_eq!(places(&out.documents[1].0, &files, reference), [expected]);
}

/// Text copied into a doc comment has no place in its file; what the
/// comment itself says around it has.
#[tokio::test]
async fn copies_leave_the_rest_its_places() {
    let f = "As :fk:func:`mine`.\n\\copydoc g\nLast see:fk:func:`glued` word.\n";
    let g = "Theirs is :fk:func:`theirs`, see:fk:func:`twice`.\n";
    let source = format!("{f}{g}");
    let at = |line: &str| u32::try_from(source.find(line).unwrap()).unwrap();
    let located = |name: &str, docs: &str, lines: &[u32]| {
        json!({
            "kind": "function", "path": ["pkg", name], "docs": docs,
            "docs_map": lsdocs_apidoc::docs_map_of_lines(docs, lines),
            "location": {"file": "src/pkg.fk", "line": 1},
        })
    };
    let members = [
        located("f", f, &[at("As"), at("\\copydoc"), at("Last")]),
        located("g", g, &[at("Theirs")]),
    ];
    let page = "```{fk:auto-function} pkg.f\n```\n\n```{fk:auto-function} pkg.g\n```\n";
    let out = build_run(
        &[("a.md", page)],
        json!({
            "items": [{"kind": "module", "path": ["pkg"], "members": members}],
            "doc_format": "rst", "doc_style": "doxygen",
        }),
    )
    .await;

    let files = [("a.md", page), ("src/pkg.fk", source.as_str())];
    let reference = |n: &Node| matches!(n, Node::PendingReference(_));
    assert_eq!(
        places(&out.documents[0].0, &files, reference),
        [
            ("src/pkg.fk", ":fk:func:`mine`"),
            ("a.md", "```{fk:auto-function} pkg.f\n```"),
            ("src/pkg.fk", ":fk:func:`theirs`"),
        ]
    );
    // Once each, where they are written.
    let mut found: Vec<u32> = super::lint(&out).into_iter().map(|f| f.2).collect();
    found.sort_unstable();
    assert_eq!(
        found,
        [at("see:fk:func:`glued`") + 3, at("see:fk:func:`twice`") + 3]
    );
}

/// Also if a section stands between the text and what is copied.
#[tokio::test]
async fn copies_after_a_section_leave_the_rest_its_places() {
    let source = "As {fk:func}`mine`.\n\n@param x It.\n\n\\copydoc g\n";
    let g = json!({"kind": "function", "path": ["pkg", "g"], "docs": "Theirs."});
    let f = json!({
        "kind": "function", "path": ["pkg", "f"], "docs": source,
        "docs_map": lsdocs_apidoc::docs_map_of_lines(source, &[0, 20, 21, 34, 35]),
        "location": {"file": "src/pkg.fk", "line": 1},
    });
    let out = build_run(
        &[("a.md", "```{fk:auto-function} pkg.f\n```\n")],
        json!({
            "items": [{"kind": "module", "path": ["pkg"], "members": [f, g]}],
            "doc_style": "doxygen",
        }),
    )
    .await;
    let document = &out.documents[0].0;
    let theirs = |n: &Node| matches!(n, Node::Text(t) if t.value == "Theirs.");
    assert!(document.descendants().any(theirs), "{document:?}");
    let reference = |n: &Node| matches!(n, Node::PendingReference(_));
    assert_eq!(
        places(document, &[("src/pkg.fk", source)], reference),
        [("src/pkg.fk", "{fk:func}`mine`")]
    );
}

/// A problem in copied text is not said to be in the file it is copied to.
#[tokio::test]
async fn problems_in_copies_are_not_of_the_file() {
    let function = |name: &str, docs: &str| {
        let starts: Vec<u32> = (0..3).map(|i| i * 20).collect();
        json!({
            "kind": "function", "path": ["pkg", name], "docs": docs,
            "docs_map": lsdocs_apidoc::docs_map_of_lines(docs, &starts),
            "location": {"file": format!("src/{name}.fk"), "line": 1},
        })
    };
    let members = [
        function("f", "Mine.\n\\copydoc g\nLast."),
        function("g", "A :nope:`x` role, and more."),
    ];
    let out = build_run(
        &[("a.md", "```{fk:auto-function} pkg.f\n```\n")],
        json!({
            "items": [{"kind": "module", "path": ["pkg"], "members": members}],
            "doc_format": "rst", "doc_style": "doxygen",
        }),
    )
    .await;
    let found: Vec<_> = out
        .documents
        .iter()
        .flat_map(|(_, d)| d)
        .chain(&out.project_diagnostics)
        .filter(|d| d.message.contains("nope"))
        .collect();
    let [problem] = found[..] else {
        panic!("{found:?}");
    };
    assert!(
        problem.message.starts_with("in a doc comment: "),
        "{problem:?}"
    );
    assert_eq!(problem.source, None);
}

/// Blank lines have no place either: they are not copied text.
#[tokio::test]
async fn findings_on_blank_lines_are_reported() {
    let docs = "Mine.\n   \nLast  \nx.";
    let out = build_run(
        &[("guide.md", "```{fk:auto-function} pkg.f0\n```\n")],
        json!({"items": super::located(docs, &[vec![0, 6, 10, 17]]), "doc_format": "rst"}),
    )
    .await;
    let found = super::lint(&out);
    assert_eq!(found.len(), 2, "{found:?}");
}

/// So the warning about a name that is not there is where it is written.
#[tokio::test]
async fn see_also_points_into_its_file() {
    let source = "fk pkg\n# The nope, helper() and gone.\n# \n# @param x nope\n# @see nope\n# @see helper(), gone.\n# @see https://example.com/a\n";
    let options = json!({"items": pkg_in(source), "doc_style": "jsdoc"});
    let out = build_run(&[("guide.md", PLACE_PKG)], options).await;
    let (guide, _) = &out.documents[0];
    let files = [("src/pkg.fk", source)];
    assert_eq!(
        places(guide, &files, |n| matches!(
            n,
            Node::PendingReference(_) | Node::Link(_)
        )),
        [
            ("src/pkg.fk", "nope"),
            ("src/pkg.fk", "helper()"),
            ("src/pkg.fk", "gone"),
            ("src/pkg.fk", "https://example.com/a"),
        ]
    );
    let lines = guide
        .descendants()
        .filter(|n| matches!(n, Node::PendingReference(_)))
        .filter_map(Node::span)
        .map(|s| source[..s.start as usize].matches('\n').count());
    assert_eq!(lines.collect::<Vec<_>>(), [4, 5, 5]);
}
