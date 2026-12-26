//! The options of the auto directives.

#![allow(clippy::unwrap_used, clippy::panic)]

use lsdocs_plugin_sdk::doctree::{Document, Node, plain_text};
use serde_json::{Value, json};

use super::{block, build, build_run, links, shown_block};

/// The bold titles and the emphasized and code texts in `node`.
fn marks(node: &Node) -> Vec<String> {
    node.descendants()
        .filter_map(|n| match n {
            Node::Strong(s) => Some(format!("**{}**", plain_text(&s.children))),
            Node::Emphasis(e) => Some(format!("*{}*", plain_text(&e.children))),
            Node::InlineCode(c) => Some(format!("`{}`", c.value)),
            _ => None,
        })
        .collect()
}

/// `pkg.f`, documented with `docs`.
fn function(docs: &str) -> Value {
    json!([{"kind": "module", "path": ["pkg"], "members": [
        {"kind": "function", "path": ["pkg", "f"], "docs": docs},
    ]}])
}

fn place(options: &str) -> String {
    format!("```{{fk:auto-function}} pkg.f\n{options}\n```\n")
}

#[tokio::test]
async fn preset_sets_the_style_and_its_markup() {
    let shown = |docs: &'static str, preset: &'static str, settings: Value| async move {
        let mut options = settings;
        options["items"] = function(docs);
        let page = place(&format!(":dialect-preset: {preset}"));
        let out = build(&[("guide.md", &page)], options).await;
        assert!(out[0].1.is_empty(), "{:?}", out[0].1);
        marks(block(&out[0].0, "fk.pkg.f"))
    };
    let md = || json!({"doc_format": "md", "doc_style": "plain"});
    let rst = || json!({"doc_format": "rst", "doc_style": "plain"});
    // Each of these is written in one markup.
    let sphinx = "Reads ``a``.\n\n:param x: The ``x``.";
    assert_eq!(
        shown(sphinx, "sphinx", md()).await,
        ["`a`", "**Parameters**", "**x**", "`x`"]
    );
    let tags = "Reads _a_.\n\n@param x The _x_.";
    for preset in ["doxygen", "jsdoc"] {
        assert_eq!(
            shown(tags, preset, rst()).await,
            ["*a*", "**Parameters**", "**x**", "*x*"],
            "{preset}"
        );
    }
    // These are not: the markup stays what it is set to.
    let google = "Reads.\n\nArgs:\n    x: The _x_.";
    assert_eq!(
        shown(google, "google", md()).await,
        ["**Parameters**", "**x**", "*x*"]
    );
    assert_eq!(
        shown(google, "google", rst()).await,
        ["**Parameters**", "**x**"]
    );
}

/// `pkg.C`, documented with `docs`, and its methods `a` and `b`.
fn class(docs: &str) -> Value {
    json!({"doc_style": "plain", "items": [{"kind": "module", "path": ["pkg"], "members": [
        {"kind": "class", "path": ["pkg", "C"], "docs": docs, "members": [
            {"kind": "method", "path": ["pkg", "C", "a"], "docs": "A.\n\n@param x X."},
            {"kind": "method", "path": ["pkg", "C", "b"], "docs": "B.\n\nArgs:\n    y: Y."},
        ]},
    ]}]})
}

const CLASS: &str = "```{fk:auto-class} pkg.C\n:dialect-preset: jsdoc\n```\n";

#[tokio::test]
async fn preset_is_that_of_what_the_directive_shows() {
    let out = build(&[("guide.md", CLASS)], class("C.")).await;
    let has_section = |doc: &Document, id: &str| !marks(block(doc, id)).is_empty();
    assert!(has_section(&out[0].0, "fk.pkg.C.a"));
    assert!(!has_section(&out[0].0, "fk.pkg.C.b"));

    // What a doc comment places too, unless it has its own.
    let docs = "C.\n\n```{fk:auto-method} a\n```\n\n\
                ```{fk:auto-method} b\n:dialect-preset: google\n```\n";
    let out = build(&[("guide.md", CLASS)], class(docs)).await;
    assert!(out[0].1.is_empty(), "{:?}", out[0].1);
    assert!(has_section(&out[0].0, "fk.pkg.C.a"));
    assert!(has_section(&out[0].0, "fk.pkg.C.b"));
}

#[tokio::test]
async fn preset_is_per_directive() {
    let jsdoc = place(":dialect-preset: jsdoc");
    let mut options = json!({"doc_style": "plain"});
    options["items"] = function("F.\n\n@param x X.");
    let out = build(&[("a.md", &jsdoc), ("b.md", &place(""))], options).await;
    let shown = |i: usize| marks(shown_block(&out[i].0, &["pkg", "f"]));
    assert_eq!(shown(0), ["**Parameters**", "**x**"]);
    assert!(shown(1).is_empty());
}

#[tokio::test]
async fn unknown_preset_is_a_warning() {
    let page = place(":dialect-preset: rustdoc");
    let out = build_run(&[("guide.md", &page)], json!({"items": function("F.")})).await;
    let (guide, diagnostics) = &out.documents[0];
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(
        diagnostics[0].message,
        "fk:auto-function: unknown `dialect-preset` `rustdoc` (one of `plain`, `google`, \
         `numpy`, `sphinx`, `doxygen`, `jsdoc`)"
    );
    assert!(diagnostics[0].span.is_some());
    block(guide, "fk.pkg.f");
}

/// The summary tables directly in `nodes`: each's title, then a line per
/// row.
fn summary(nodes: &[Node]) -> Vec<String> {
    let mut out = Vec::new();
    for pair in nodes.windows(2) {
        let [Node::Paragraph(title), Node::Table(table)] = pair else {
            continue;
        };
        out.push(format!("{}:", plain_text(&title.children)));
        for row in &table.children {
            let cells: Vec<String> = row
                .children()
                .iter()
                .map(|cell| plain_text(cell.children()))
                .collect();
            out.push(cells.join(" | "));
        }
    }
    out
}

/// The module `pkg`: a class with a method, two functions, a submodule.
fn module() -> Value {
    json!({"doc_format": "md", "doc_style": "google", "items": [{
        "kind": "module", "path": ["pkg"], "docs": "The package.", "members": [
            {"kind": "function", "path": ["pkg", "f"],
             "docs": "Runs {fk:func}`g`, e.g. twice.\nOr more.\n\nLater.\n\nArgs:\n    x: X."},
            {"kind": "class", "path": ["pkg", "C"], "docs": "# Title\n\nA class.", "members": [
                {"kind": "method", "path": ["pkg", "C", "m"], "docs": "Goes."},
            ]},
            {"kind": "function", "path": ["pkg", "g"]},
            {"kind": "module", "path": ["pkg", "sub"], "docs": "Below.", "members": [
                {"kind": "function", "path": ["pkg", "sub", "h"], "docs": "Deep."},
            ]},
        ],
    }]})
}

const TABLES: [&str; 7] = [
    "Functions:",
    "f() | Runs g(), e.g. twice.\nOr more.",
    "g() | ",
    "Classes:",
    "C | A class.",
    "Modules:",
    "sub | Below.",
];

#[tokio::test]
async fn summary_lists_the_members_before_them() {
    let page = "```{fk:auto-module} pkg\n:with-summary:\n```\n";
    let out = build(&[("guide.md", page)], module()).await;
    let (guide, diagnostics) = &out[0];
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let shown = block(guide, "fk.pkg").children();
    assert_eq!(summary(shown), TABLES);
    let first = |f: &dyn Fn(&Node) -> bool| shown.iter().position(f).unwrap();
    let table = first(&|n| matches!(n, Node::Table(_)));
    assert!(first(&|n| matches!(n, Node::Paragraph(_))) < table);
    assert!(table < first(&|n| matches!(n, Node::Custom(_))));
    // The submodule is on no page, and no member has a summary of its own.
    assert_eq!(
        links(&shown[..first(&|n| matches!(n, Node::Custom(_)))]),
        [
            "f() -> #fk.pkg.f",
            "g() -> #fk.pkg.g",
            "g() -> #fk.pkg.g",
            "C -> #fk.pkg.C"
        ]
    );
    assert!(summary(block(guide, "fk.pkg.C").children()).is_empty());
}

#[tokio::test]
async fn summary_without_members_links_to_where_they_are() {
    let index = "```{fk:auto-module} pkg\n:no-members:\n:with-summary:\n```\n";
    let class = "```{fk:auto-class} pkg.C\n:with-summary:\n```\n";
    let sub = "```{fk:auto-module} pkg.sub\n```\n";
    let pages = [("index.md", index), ("api/c.md", class), ("sub.md", sub)];
    let out = build(&pages, module()).await;
    let page = |name: &str| &out.iter().find(|(d, _)| d.source == name).unwrap().0;
    let shown = block(page("index.md"), "fk.pkg").children();
    assert_eq!(summary(shown), TABLES);
    assert_eq!(
        links(shown),
        ["C -> api/c.md#fk.pkg.C", "sub -> sub.md#fk.pkg.sub"]
    );
    assert!(!shown.iter().any(|n| matches!(n, Node::Custom(_))));
    let shown = block(page("api/c.md"), "fk.pkg.C").children();
    assert_eq!(summary(shown), ["Methods:", "m() | Goes."]);
}

#[tokio::test]
async fn summary_of_a_group() {
    let mut options = module();
    options["groups"] = json!({"Main": ["pkg.f", "pkg.C.m"]});
    let page = "```{fk:auto-group} Main\n:with-summary:\n```\n";
    let out = build(&[("guide.md", page)], options).await;
    let (guide, _) = &out[0];
    assert_eq!(
        summary(&guide.children),
        [
            "Functions:",
            "pkg.f() | Runs g(), e.g. twice.\nOr more.",
            "Methods:",
            "pkg.C.m() | Goes."
        ]
    );
    assert!(matches!(guide.children[4], Node::Custom(_)));
}

/// Overloads are one row; a member its item's doc comment places is
/// listed too.
#[tokio::test]
async fn summary_has_each_member_once() {
    let mut options = class("C.\n\n```{fk:auto-method} b\n```\n");
    let members = &mut options["items"][0]["members"][0]["members"];
    let overload = json!({"kind": "method", "path": ["pkg", "C", "a"], "docs": "Again."});
    members.as_array_mut().unwrap().push(overload);
    let page = "```{fk:auto-class} pkg.C\n:with-summary:\n```\n";
    let out = build(&[("guide.md", page)], options).await;
    let shown = block(&out[0].0, "fk.pkg.C").children();
    assert_eq!(summary(shown), ["Methods:", "a() | A.", "b() | B."]);
}

/// They are reported with the member's documentation.
#[tokio::test]
async fn summary_repeats_no_warnings_and_no_ids() {
    let mut options = module();
    options["items"][0]["members"][1]["members"][0]["docs"] =
        json!("Goes <a id=\"here\"></a> to see:fk:func:`x` {fk:func}`dup`.");
    options["doc_format"] = json!("md");
    for name in ["A", "B"] {
        let dup = json!({"kind": "class", "path": ["pkg", name], "members": [
            {"kind": "method", "path": ["pkg", name, "dup"]}]});
        options["items"][0]["members"]
            .as_array_mut()
            .unwrap()
            .push(dup);
    }
    let all = "```{fk:auto-module} pkg\n```\n";
    let class = "```{fk:auto-class} pkg.C\n:with-summary:\n```\n";
    let count = |out: &super::TestRun| {
        let on_pages: usize = out.documents.iter().map(|(_, d)| d.len()).sum();
        on_pages + out.project_diagnostics.len()
    };
    let with = build_run(&[("a.md", all), ("b.md", class)], options.clone()).await;
    let without = class.replace(":with-summary:\n", "");
    let without = build_run(&[("a.md", all), ("b.md", &without)], options).await;
    assert_eq!(count(&with), count(&without), "{with:?}");
}

/// What a doc comment places depends on how it is read: a member is in
/// one place wherever the item is shown.
#[tokio::test]
async fn members_are_shown_under_every_preset() {
    // Placed by the comment in one markup, and text in the other.
    for docs in [
        "C.\n\n.. fk:auto-method:: b\n",
        "C.\n\n```{fk:auto-method} b\n```\n",
    ] {
        let mut options = class(docs);
        options["doc_format"] = json!("rst");
        let plain = "```{fk:auto-class} pkg.C\n```\n";
        for pages in [
            vec![("a.md", plain.to_owned()), ("b.md", CLASS.to_owned())],
            vec![("a.md", CLASS.to_owned()), ("b.md", plain.to_owned())],
            vec![("a.md", format!("{plain}\n{CLASS}"))],
        ] {
            let pages: Vec<(&str, &str)> = pages.iter().map(|(n, t)| (*n, t.as_str())).collect();
            let out = build(&pages, options.clone()).await;
            for (doc, _) in &out {
                let shown = |name: &str| {
                    let path = json!(["pkg", "C", name]);
                    doc.descendants()
                        .filter(|n| {
                            matches!(n, Node::Custom(c)
                                if c.attrs.get("scope") == Some(&path))
                        })
                        .count()
                };
                let times = if pages.len() == 1 { 2 } else { 1 };
                assert_eq!((shown("a"), shown("b")), (times, times), "{docs} {pages:?}");
            }
        }
    }
}

/// The module `pkg.parse`, which no page has, is not the function.
#[tokio::test]
async fn summary_links_to_no_other_item_of_the_name() {
    let mut options = module();
    options["items"][0]["members"] = json!([
        {"kind": "function", "path": ["pkg", "parse"], "docs": "Parses."},
        {"kind": "module", "path": ["pkg", "parse"], "docs": "Parsing."},
        {"kind": "function", "path": ["pkg", "operator()"]},
        {"kind": {"other": "re-export"}, "path": ["pkg", "x"]},
        {"kind": "variant", "path": ["pkg", "v"]},
    ]);
    let page = "```{fk:auto-module} pkg\n:with-summary:\n```\n";
    let out = build(&[("guide.md", page)], options).await;
    let shown = block(&out[0].0, "fk.pkg").children();
    assert_eq!(
        summary(shown),
        [
            "Functions:",
            "parse() | Parses.",
            "operator() | ",
            "Modules:",
            "parse | Parsing.",
            "Re-exports:",
            "x | ",
            "Enum members:",
            "v | ",
        ]
    );
    let found = links(shown);
    assert!(found.contains(&"parse() -> #fk.pkg.parse-function".to_owned()));
    assert!(
        !found.iter().any(|l| l.starts_with("parse ->")),
        "{found:?}"
    );
}

/// A reference nothing has is reported where the item is documented.
#[tokio::test]
async fn summary_leaves_unresolved_references_as_text() {
    let mut options = module();
    options["items"][0]["members"][1]["members"][0]["docs"] = json!("Like {fk:func}`gone`.");
    let page = "```{fk:auto-class} pkg.C\n:with-summary:\n```\n";
    let out = build(&[("guide.md", page)], options).await;
    let shown = block(&out[0].0, "fk.pkg.C").children();
    assert_eq!(summary(shown), ["Methods:", "m() | Like gone()."]);
    let pending = out[0].0.descendants();
    let pending = pending.filter(|n| matches!(n, Node::PendingReference(_)));
    assert_eq!(pending.count(), 1);
}

/// A group tag is read as the settings say, and shown under no preset.
#[tokio::test]
async fn group_tags_are_not_shown_under_a_preset() {
    let page = "```{fk:auto-function} pkg.f\n:dialect-preset: doxygen\n```\n\n\
                ```{fk:auto-group} Main\n```\n";
    let mut options = json!({"doc_format": "rst", "doc_style": "sphinx"});
    options["items"] = function(":group: Main\n\nF.");
    let out = build(&[("guide.md", page)], options).await;
    assert!(out[0].1.is_empty(), "{:?}", out[0].1);
    let text = plain_text(block(&out[0].0, "fk.pkg.f").children());
    assert!(text.contains("F.") && !text.contains("group"), "{text}");
}

const MODULE: &str = "```{fk:auto-module} pkg\n```\n";

/// The summary of `pkg`, and how many members are shown, with `defaults`
/// set and `flags` on the directive.
async fn shown_by_default(defaults: Value, flags: &str) -> (bool, usize) {
    let mut options = module();
    options["auto_directive_defaults"] = defaults;
    let page = MODULE.replace("\n```", &format!("\n{flags}```"));
    let out = build(&[("guide.md", &page)], options).await;
    let (guide, diagnostics) = &out[0];
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let shown = block(guide, "fk.pkg").children();
    let members = shown.iter().filter(|n| matches!(n, Node::Custom(_)));
    (!summary(shown).is_empty(), members.count())
}

#[tokio::test]
async fn flags_have_defaults_a_directive_deviates_from() {
    let on = || json!({"with-summary": true, "no-members": true});
    assert_eq!(shown_by_default(json!({}), "").await, (false, 3));
    assert_eq!(shown_by_default(on(), "").await, (true, 0));
    assert_eq!(shown_by_default(on(), ":no-summary:\n").await, (false, 0));
    assert_eq!(shown_by_default(on(), ":with-members:\n").await, (true, 3));
    // A domain's own come before those of all.
    let own = json!({"with-summary": true, "fk": {"with-summary": false, "no-members": true}});
    assert_eq!(shown_by_default(own, "").await, (false, 0));
    let own = json!({"with-summary": true, "fk": {"no-members": true}});
    assert_eq!(shown_by_default(own, "").await, (true, 0));
}

#[tokio::test]
async fn default_flags_hold_in_doc_comments() {
    let mut options = module();
    options["auto_directive_defaults"] = json!({"with-summary": true});
    options["items"][0]["docs"] = json!("The package.\n\n```{fk:auto-class} C\n```\n");
    let out = build(&[("guide.md", MODULE)], options).await;
    let class = block(&out[0].0, "fk.pkg.C").children();
    assert_eq!(summary(class), ["Methods:", "m() | Goes."]);
}

/// From the most to the least specific: the directive, the file's entry,
/// the default, the plugin-wide style.
#[tokio::test]
async fn default_preset_ranks_between_the_settings() {
    let shown = |settings: Value, flags: &'static str| async move {
        let mut options = settings;
        options["items"] = function("Reads _a_.\n\n@param x The _x_.\n\nArgs:\n    y: Y.");
        options["items"][0]["members"][0]["location"] = json!({"file": "src/a.fk", "line": 1});
        let out = build(&[("guide.md", &place(flags))], options).await;
        assert!(out[0].1.is_empty(), "{:?}", out[0].1);
        marks(block(&out[0].0, "fk.pkg.f"))
    };
    let set = |more: Value| {
        let mut all = json!({
            "doc_format": "rst", "doc_style": "google",
            "auto_directive_defaults": {"dialect-preset": "jsdoc"},
        });
        for (key, value) in more.as_object().unwrap() {
            all[key] = value.clone();
        }
        all
    };
    let google = ["**Parameters**", "**y**"];
    // Its markup too: Markdown, not the reStructuredText set.
    let jsdoc = shown(set(json!({})), "").await;
    assert_eq!(jsdoc[..4], ["*a*", "**Parameters**", "**x**", "*x*"]);
    // A path with a style of its own takes nothing from the default.
    let entry = set(json!({"paths": [{"path": "src", "doc_style": "google"}]}));
    assert_eq!(shown(entry, "").await, google);
    // One with only a format takes the style.
    let entry = set(json!({"paths": [{"path": "src", "doc_format": "rst"}]}));
    assert_eq!(shown(entry, "").await[..2], ["**Parameters**", "**x**"]);
    // `google` says nothing of the markup: it is the one set, not the
    // default preset's.
    assert_eq!(
        shown(set(json!({})), ":dialect-preset: google").await,
        google
    );
    // The groups the default's tags name exist.
    let mut options = set(json!({}));
    options["items"] = function("F.\n\n@group Main");
    let page = "```{fk:auto-group} Main\n```\n";
    let out = build(&[("guide.md", page)], options).await;
    block(&out[0].0, "fk.pkg.f");
}

/// Two domains of one plugin, in one file.
#[tokio::test]
async fn default_preset_of_one_domain() {
    let item = |domain: &str, kind: &str| {
        json!({"kind": kind, "path": [domain], "domain": domain,
               "docs": "M.\n\n@param x X.", "location": {"file": "lib.h", "line": 1}})
    };
    let options = json!({
        "doc_style": "plain",
        "items": [item("c", "function"), item("tl", "module")],
        "auto_directive_defaults": {"dialect-preset": "jsdoc", "c": {"dialect-preset": "plain"}},
    });
    let page = "```{c:auto-function} c\n```\n\n```{tl:auto-module} tl\n```\n";
    let out = super::build_family(&[("guide.md", page)], options).await;
    let (guide, diagnostics) = &out.documents[0];
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert!(marks(shown_block(guide, &["c"])).is_empty());
    assert_eq!(
        marks(shown_block(guide, &["tl"])),
        ["**Parameters**", "**x**"]
    );
}

#[test]
fn wrong_defaults_are_errors() {
    let check = |defaults: Value| {
        let settings = json!({"auto_directive_defaults": defaults});
        crate::family::check_settings(&super::TestFamily, &settings)
    };
    assert_eq!(
        check(json!({"with-summary": true, "c": {"no-members": false}})),
        Ok(())
    );
    for (wrong, message) in [
        (
            json!({"summary": true}),
            "`auto_directive_defaults`: unknown option `summary` (one of `no-members`, \
             `with-summary`, `no-text`, `dialect-preset`, or a table for a domain: `tl`, `c`)",
        ),
        (
            json!({"c": {"tl": {}}}),
            "`auto_directive_defaults.c`: unknown option `tl` (one of `no-members`, \
             `with-summary`, `no-text`, `dialect-preset`)",
        ),
        (
            json!({"no-members": "yes"}),
            "`auto_directive_defaults`: `no-members` must be `true` or `false`, not `\"yes\"`",
        ),
        (
            json!({"c": {"dialect-preset": "rustdoc"}}),
            "`auto_directive_defaults.c`: unknown `dialect-preset` `rustdoc` (one of `plain`, \
             `google`, `numpy`, `sphinx`, `doxygen`, `jsdoc`)",
        ),
        (
            json!({"c": true}),
            "`auto_directive_defaults`: `c` must be a table, not `true`",
        ),
    ] {
        assert_eq!(check(wrong), Err(message.to_owned()));
    }
}
