//! The pages generated for a project's API.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::{Path, PathBuf};

use lsdocs_plugin_sdk::Setup;
use lsdocs_plugin_sdk::doctree::{Document, Node, plain_text};
use lsdocs_plugin_sdk::protocol::InitializeParams;
use lsdocs_plugin_sdk::testing::{TestRun, context_with_parsers, run};
use serde_json::{Value, json};

use super::pages_templates::project;
use super::{Fake, find, links, shown_block};
use crate::pages::layout::Page;
use crate::plugin;

/// Runs the plugin over `written` in the project directory `root`, whose
/// source directory is `docs`.
async fn try_build(
    root: &Path,
    written: &[(&str, &str)],
    options: Value,
    parsers: Vec<lsdocs_plugin_sdk::Plugin>,
) -> Result<TestRun, String> {
    let syntax = crate::syntax(&Fake, false);
    let documents = written
        .iter()
        .map(|(source, text)| {
            lsdocs_parser_markdown::myst::parse_with_syntax(source, text, &syntax).0
        })
        .collect();
    let mut init = InitializeParams::default();
    init.project.root = Some(root.to_string_lossy().into_owned());
    init.project.source_dir = Some(root.join("docs").to_string_lossy().into_owned());
    let plugin = plugin(Fake, "0.0.0");
    let ctx = context_with_parsers(&plugin, &Setup::with_settings(init, options), parsers);
    run(&plugin, &ctx, documents)
        .await
        .map_err(|e| e.to_string())
}

fn parsers() -> Vec<lsdocs_plugin_sdk::Plugin> {
    vec![
        lsdocs_parser_markdown::myst::plugin(),
        lsdocs_parser_rst::plugin(),
    ]
}

async fn build(written: &[(&str, &str)], items: Value, pages: Value) -> TestRun {
    let options = json!({"items": items, "pages": pages});
    try_build(Path::new("no-such-directory"), written, options, parsers())
        .await
        .unwrap()
}

/// No problem at all.
fn clean(run: TestRun) -> Vec<Document> {
    assert!(
        run.project_diagnostics.is_empty(),
        "{:?}",
        run.project_diagnostics
    );
    for (doc, diagnostics) in &run.documents {
        assert!(diagnostics.is_empty(), "{}: {diagnostics:?}", doc.source);
    }
    run.into_documents()
}

fn sources(docs: &[Document]) -> Vec<&str> {
    docs.iter().map(|d| d.source.as_str()).collect()
}

fn page<'a>(docs: &'a [Document], source: &str) -> &'a Document {
    docs.iter()
        .find(|d| d.source == source)
        .unwrap_or_else(|| panic!("no {source} in {:?}", sources(docs)))
}

/// The names of the items on `doc`, in order.
fn shown(doc: &Document) -> Vec<String> {
    doc.descendants()
        .filter_map(|n| match n {
            Node::Custom(c) if c.kind == "api-item" => c.attrs.get("scope"),
            _ => None,
        })
        .map(|scope| {
            let path: Vec<String> = serde_json::from_value(scope.clone()).unwrap();
            path.join(".")
        })
        .collect()
}

fn pkg() -> Value {
    json!([{"kind": "module", "path": ["pkg"], "docs": "The package.", "members": [
        {"kind": "module", "path": ["pkg", "sub"], "docs": "Below. See {fk:func}`f`.", "members": [
            {"kind": "constant", "path": ["pkg", "sub", "LIMIT"]},
        ]},
        {"kind": "class", "path": ["pkg", "C"], "docs": "A class.", "members": [
            {"kind": "method", "path": ["pkg", "C", "run"]},
        ]},
        {"kind": "function", "path": ["pkg", "f"], "docs": "Does."},
    ]}])
}

#[tokio::test]
async fn page_for_each_module() {
    for markup in ["md", "rst"] {
        let run = build(&[], pkg(), json!({"root": "api", "markup": markup})).await;
        let docs = clean(run);
        assert_eq!(
            sources(&docs),
            [
                format!("api/index.{markup}"),
                format!("api/pkg/index.{markup}"),
                format!("api/pkg/sub/index.{markup}"),
            ]
        );
        assert_eq!(docs[0].metadata["title"], json!("API"));
        assert_eq!(docs[1].metadata["title"], json!("pkg"));
        assert_eq!(docs[1].metadata["generated"], json!(true));
        find(&docs[1], "fk.pkg");
        find(&docs[1], "fk.pkg.C");
        assert_eq!(shown(&docs[1]), ["pkg", "pkg.C", "pkg.C.run", "pkg.f"]);
        assert_eq!(
            links(&docs[1].children),
            [
                format!("sub -> sub/index.{markup}#fk.pkg.sub"),
                // In the first paragraph of its doc comment.
                "f() -> #fk.pkg.f".to_owned(),
                "C -> #fk.pkg.C".to_owned(),
                "f() -> #fk.pkg.f".to_owned(),
            ]
        );
        // What the parser read of the text is at no place in a file.
        assert!(docs[1].descendants().all(|n| n.span().is_none()));
        assert_eq!(
            links(&docs[0].children),
            [format!("pkg -> pkg/index.{markup}")]
        );
    }
}

#[tokio::test]
async fn page_for_each_class() {
    let run = build(&[], pkg(), json!({"root": "api", "split": "class"})).await;
    let docs = clean(run);
    assert_eq!(
        sources(&docs),
        [
            "api/index.md",
            "api/pkg/index.md",
            "api/pkg/C.md",
            "api/pkg/sub/index.md"
        ]
    );
    assert_eq!(shown(&docs[1]), ["pkg", "pkg.f"]);
    assert_eq!(shown(&docs[2]), ["pkg.C", "pkg.C.run"]);
    assert!(links(&docs[1].children).contains(&"C -> C.md#fk.pkg.C".to_owned()));
}

#[tokio::test]
async fn page_for_each_item() {
    let run = build(&[], pkg(), json!({"root": "api", "split": "item"})).await;
    let docs = clean(run);
    assert_eq!(shown(page(&docs, "api/pkg/index.md")), ["pkg"]);
    assert_eq!(shown(page(&docs, "api/pkg/f.md")), ["pkg.f"]);
}

/// A module of nothing, and one of re-exports only.
#[tokio::test]
async fn modules_with_little_in_them() {
    let items = json!([
        {"kind": "module", "path": ["empty"]},
        {"kind": "module", "path": ["pkg"], "members": [
            {"kind": "class", "path": ["pkg", "D"], "reexport_of": ["impl", "D"]},
            {"kind": "function", "path": ["pkg", "ext"], "reexport_of": ["other", "ext"]},
        ]},
        {"kind": "module", "path": ["impl"], "members": [
            {"kind": "class", "path": ["impl", "D"]},
        ]},
    ]);
    for split in ["module", "class", "item"] {
        let run = build(&[], items.clone(), json!({"root": "api", "split": split})).await;
        let docs = clean(run);
        let empty = page(&docs, "api/empty/index.md");
        assert_eq!(shown(empty), ["empty"]);
        assert!(!empty.descendants().any(|n| matches!(n, Node::Table(_))));
        // The class is on the page of its own module, or its own.
        let at = if split == "module" {
            "api/impl/index.md"
        } else {
            "api/impl/D.md"
        };
        find(page(&docs, at), "fk.impl.D");
        let exports = page(&docs, "api/pkg/index.md");
        let listed: &[&str] = match split {
            "module" => &["pkg", "pkg.D", "pkg.ext"],
            // One with a page is only in the summary.
            _ => &["pkg", "pkg.ext"],
        };
        assert_eq!(shown(exports), listed, "{split}");
        let url = format!("../{}#fk.impl.D", at.strip_prefix("api/").unwrap());
        assert!(links(&exports.children).contains(&format!("D -> {url}")));
    }
}

#[tokio::test]
async fn no_pages_without_a_root() {
    let written = [("a.md", "```{fk:auto-module} pkg\n```\n")];
    for pages in [json!({}), json!({"split": "class"})] {
        assert_eq!(
            sources(&clean(build(&written, pkg(), pages).await)),
            ["a.md"]
        );
    }
}

#[tokio::test]
async fn written_page_takes_the_place() {
    for extension in ["md", "rst"] {
        let written = format!("pkg/index.{extension}");
        let root = project(
            &format!("written-{extension}"),
            &[(&format!("docs/api/{written}"), "Mine.\n")],
        );
        let options = json!({"items": pkg(), "pages": {"root": "api"}});
        let docs = clean(try_build(&root, &[], options, parsers()).await.unwrap());
        std::fs::remove_dir_all(root).unwrap();
        assert_eq!(sources(&docs), ["api/index.md", "api/pkg/sub/index.md"]);
        assert_eq!(links(&docs[0].children), [format!("pkg -> {written}")]);
    }
}

#[tokio::test]
async fn parser_warnings_name_the_template() {
    let root = project(
        "warning",
        &[("t/module.rst.jinja", "A longer title\n=====\n\nText.\n")],
    );
    let options = json!({"items": pkg(), "pages": {"root": "api", "templates": "t"}});
    let run = try_build(&root, &[], options, parsers()).await.unwrap();
    std::fs::remove_dir_all(root).unwrap();
    let found: Vec<_> = run
        .project_diagnostics
        .iter()
        .map(|d| (d.source.clone().unwrap(), d.span, d.message.clone()))
        .collect();
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0].0, "t/module.rst.jinja");
    assert!(found[0].1.is_none());
    assert!(found[0].2.contains("underline"), "{}", found[0].2);
    assert!(
        found[0].2.ends_with("(in `api/pkg/index.rst`)"),
        "{}",
        found[0].2
    );
}

#[tokio::test]
async fn problems_stop_the_build() {
    let of = async |test: &str, template: &str, markup: &str| {
        let root = project(test, &[("t/item.md.jinja", template)]);
        let pages = json!({"root": "api", "templates": "t", "markup": markup});
        let options = json!({"items": pkg(), "pages": pages});
        let only_md = vec![lsdocs_parser_markdown::myst::plugin()];
        let out = try_build(&root, &[], options, only_md).await;
        std::fs::remove_dir_all(root).unwrap();
        out.err().unwrap()
    };
    let error = of("undefined", "\n{{ nope }}", "md").await;
    assert!(
        error.contains("t/item.md.jinja:2: undefined value"),
        "{error}"
    );
    let error = of("no-parser", "", "rst").await;
    assert!(
        error.contains("`pages`: `markup` is `rst`") && error.contains("no parser takes `.rst`"),
        "{error}"
    );
}

/// A parser without directives shows them as code; a template without them
/// is for any parser.
#[tokio::test]
async fn parser_without_directives() {
    let root = project("no-directives", &[("t/item.md.jinja", "# Mine\n")]);
    let of = async |pages: Value| {
        let options = json!({"items": pkg(), "pages": pages});
        let parsers = vec![lsdocs_parser_markdown::pulldown_cmark::plugin()];
        try_build(&root, &[], options, parsers).await
    };
    let error = of(json!({"root": "api"})).await.err().unwrap();
    assert!(
        error.contains("the parser of `.md` files reads no directives"),
        "{error}"
    );
    let run = of(json!({"root": "api", "templates": "t"})).await.unwrap();
    std::fs::remove_dir_all(&root).unwrap();
    assert_eq!(clean(run).len(), 3);
}

/// Navigation that follows a toctree goes on below the page it names.
#[tokio::test]
async fn pages_name_those_below() {
    let written = [("api/pkg/C.md", "# C\n")];
    let root = project("below", &[("docs/api/pkg/C.md", "# C\n")]);
    let options = json!({"items": pkg(), "pages": {"root": "api", "split": "class"}});
    let run = try_build(&root, &written, options, parsers())
        .await
        .unwrap();
    std::fs::remove_dir_all(root).unwrap();
    let docs = clean(run);
    let below = |source: &str| page(&docs, source).metadata.get("nav_children").cloned();
    assert_eq!(below("api/index.md"), Some(json!(["/api/pkg/index.md"])));
    assert_eq!(
        below("api/pkg/index.md"),
        Some(json!(["/api/pkg/C.md", "/api/pkg/sub/index.md"]))
    );
    assert_eq!(below("api/pkg/sub/index.md"), None);
    // The navigation would be these pages only.
    let docs = clean(build(&[], pkg(), json!({"root": "."})).await);
    let index = page(&docs, "index.md");
    assert_eq!(index.metadata.get("nav_children"), None);
    // A template says otherwise.
    let own = "---\nnav_children: []\n---\n# Mine\n";
    let root = project("below-own", &[("t/module.md.jinja", own)]);
    let pages = json!({"root": "api", "templates": "t"});
    let options = json!({"items": pkg(), "pages": pages});
    let run = try_build(&root, &[], options, parsers()).await.unwrap();
    std::fs::remove_dir_all(root).unwrap();
    let docs = clean(run);
    let own = &page(&docs, "api/pkg/index.md").metadata["nav_children"];
    assert_eq!(own, &json!([]));
}

/// Where `Sub` and `sub` are one directory, the written page is known by the
/// name it has there, which is its address.
#[tokio::test]
async fn written_page_in_another_case() {
    let root = project("written-case", &[("docs/api/PKG/Index.md", "Mine.\n")]);
    let same = root.join("docs/api/pkg/index.md").exists();
    let options = json!({"items": pkg(), "pages": {"root": "api"}});
    let docs = clean(try_build(&root, &[], options, parsers()).await.unwrap());
    std::fs::remove_dir_all(root).unwrap();
    let shown = links(&docs[0].children);
    if same {
        assert_eq!(sources(&docs), ["api/index.md", "api/pkg/sub/index.md"]);
        assert_eq!(shown, ["pkg -> PKG/Index.md"]);
    } else {
        assert_eq!(docs.len(), 3);
        assert_eq!(shown, ["pkg -> pkg/index.md"]);
    }
}

/// The index has the title the settings give it, for a project with several
/// plugins.
#[tokio::test]
async fn title_of_the_index() {
    let title = async |pages: Value| {
        let docs = clean(build(&[], pkg(), pages).await);
        let index = &docs[0];
        let heading = index.descendants().find_map(|n| match n {
            Node::Heading(h) => Some(h.children.clone()),
            _ => None,
        });
        let heading = heading.unwrap();
        assert!(
            heading.iter().all(|n| matches!(n, Node::Text(_))),
            "{heading:?}"
        );
        assert_eq!(index.metadata["title"], json!(plain_text(&heading)));
        plain_text(&heading)
    };
    for markup in ["md", "rst"] {
        let pages = json!({"root": "api", "markup": markup});
        assert_eq!(title(pages).await, "API");
        for text in ["Python: *API*", "a_ `b` <c> #", "|x| & {y} $z$"] {
            let pages = json!({"root": "api", "markup": markup, "title": text});
            assert_eq!(title(pages).await, text);
        }
    }
}

/// Pages come and go as the files that make them do.
#[test]
fn depends_on_what_it_looks_for() {
    let pages = [Page {
        stem: "api/pkg/index".into(),
        kind: crate::pages::layout::PageKind::Module,
        domain: Some("fk".into()),
        item: None,
        title: "pkg".into(),
        below: Vec::new(),
    }];
    let dir = PathBuf::from("p/docs");
    let found = crate::pages::written(Some(&dir), &pages[0]);
    let files: Vec<String> = found
        .looked_for
        .iter()
        .map(|f| f.replace('\\', "/"))
        .collect();
    assert_eq!(
        files,
        ["p/docs/api/pkg/index.md", "p/docs/api/pkg/index.rst"]
    );
    assert_eq!(found.source, None);
}

/// A written page that places an item is where links go, whatever the
/// paths; the generated page shows it too.
#[tokio::test]
async fn links_go_to_written_pages() {
    let written = [
        ("a.md", "{fk:class}`pkg.C`\n"),
        ("zz.md", "```{fk:auto-class} pkg.C\n```\n"),
    ];
    for split in ["module", "class"] {
        let run = build(&written, pkg(), json!({"root": "api", "split": split})).await;
        let docs = clean(run);
        assert_eq!(
            links(&page(&docs, "a.md").children),
            ["pkg.C -> zz.md#fk.pkg.C"]
        );
        find(page(&docs, "zz.md"), "fk.pkg.C");
        let generated = if split == "module" {
            "api/pkg/index.md"
        } else {
            "api/pkg/C.md"
        };
        shown_block(page(&docs, generated), &["pkg", "C"]);
    }
}

/// A group ranks after a name, here as among written pages.
#[tokio::test]
async fn groups_on_written_pages() {
    let written = [
        ("a.md", "{fk:class}`pkg.C`\n"),
        ("zz.md", "```{fk:auto-group} g\n```\n"),
    ];
    let options = json!({
        "items": pkg(), "groups": {"g": ["pkg.C"]}, "pages": {"root": "api", "split": "class"},
    });
    let run = try_build(Path::new("none"), &written, options, parsers()).await;
    let docs = clean(run.unwrap());
    assert_eq!(
        links(&page(&docs, "a.md").children),
        ["pkg.C -> api/pkg/C.md#fk.pkg.C"]
    );
    shown_block(page(&docs, "zz.md"), &["pkg", "C"]);
}

/// A doc comment that places a member, which has a page too.
#[tokio::test]
async fn doc_comment_places_what_has_a_page() {
    let mut items = pkg();
    items[0]["docs"] = json!("The package.\n\n```{fk:auto-class} C\n```\n");
    for split in ["module", "class", "item"] {
        let run = build(&[], items.clone(), json!({"root": "api", "split": split})).await;
        let docs = clean(run);
        shown_block(page(&docs, "api/pkg/index.md"), &["pkg", "C"]);
    }
}

/// Two written pages warn as ever, beside a generated one.
#[tokio::test]
async fn two_written_pages_warn() {
    let place = "```{fk:auto-class} pkg.C\n```\n";
    let written = [("x.md", place), ("y.md", place)];
    let run = build(&written, pkg(), json!({"root": "api"})).await;
    let messages: Vec<&str> = run
        .project_diagnostics
        .iter()
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(
        messages,
        ["`fk:auto-class`: `pkg.C` is already placed on `x.md`"]
    );
}

/// The text of a title, for a name that is markup.
#[tokio::test]
async fn names_as_written() {
    let items = json!([{"kind": "module", "path": ["__init__"]}]);
    for markup in ["md", "rst"] {
        let pages = json!({"root": "api", "markup": markup});
        let docs = clean(build(&[], items.clone(), pages).await);
        let link = docs[0].descendants().find_map(|n| match n {
            Node::Link(l) => Some((plain_text(&l.children), l.url.clone())),
            _ => None,
        });
        let url = format!("__init__/index.{markup}");
        assert_eq!(link, Some(("__init__".to_owned(), url)));
    }
}

/// A name for an item that is on no page shows it.
#[tokio::test]
async fn reexport_of_what_has_no_page() {
    let items = json!([
        {"kind": "module", "path": ["geo"], "members": [
            {"kind": {"other": "re-export"}, "path": ["geo", "Round"], "reexport_of": ["geo", "shapes", "Circle"]},
            {"kind": "module", "path": ["geo", "shapes"], "members": [
                {"kind": "class", "path": ["geo", "shapes", "Circle"], "members": [
                    {"kind": "method", "path": ["geo", "shapes", "Circle", "area"]},
                ]},
            ]},
        ]},
    ]);
    for markup in ["md", "rst"] {
        for split in ["class", "item"] {
            let pages = json!({
                "root": "api", "split": split, "markup": markup, "exclude": ["geo.shapes"],
            });
            let docs = clean(build(&[], items.clone(), pages).await);
            let geo = page(&docs, &format!("api/geo/index.{markup}"));
            assert_eq!(
                shown(geo),
                ["geo", "geo.shapes.Circle", "geo.shapes.Circle.area"]
            );
            let links = links(&geo.children);
            assert!(
                links.contains(&"Round -> #fk.geo.shapes.Circle".to_owned()),
                "{links:?}"
            );
        }
    }
}

/// Such as C++'s `operator new`.
#[tokio::test]
async fn name_with_a_space() {
    let items = json!([
        {"kind": "module", "path": ["pkg"], "members": [
            {"kind": "function", "path": ["pkg", "operator new"]},
        ]},
    ]);
    for markup in ["md", "rst"] {
        let pages = json!({"root": "api", "split": "item", "markup": markup});
        let docs = clean(build(&[], items.clone(), pages).await);
        let source = format!("api/pkg/operator-new.{markup}");
        assert_eq!(shown(page(&docs, &source)), ["pkg.operator new"]);
    }
}

/// The key an author's page may have too.
#[tokio::test]
async fn generated_is_nothing_without_a_root() {
    let place = "```{fk:auto-class} pkg.C\n```\n";
    let marked = format!("---\ngenerated: true\n---\n{place}");
    let run = build(&[("x.md", &marked), ("y.md", place)], pkg(), json!({})).await;
    let messages: Vec<&str> = run
        .project_diagnostics
        .iter()
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(
        messages,
        ["`fk:auto-class`: `pkg.C` is already placed on `x.md`"]
    );
}
