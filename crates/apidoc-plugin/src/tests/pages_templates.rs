//! The templates of generated pages.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use lsdocs_plugin_sdk::Setup;
use lsdocs_plugin_sdk::doctree::{Document, Node, plain_text};
use lsdocs_plugin_sdk::protocol::InitializeParams;
use lsdocs_plugin_sdk::testing::context_with_parsers;
use serde_json::{Value, json};

use super::{Fake, TestFamily};
use crate::pages::layout::lay_out;
use crate::pages::model::Model;
use crate::pages::settings::PageSettings;
use crate::pages::templates::{Project, Templates};
use crate::{Family, Options, Single, prepare};

/// A project directory with `files`, for one test.
pub(super) fn project(test: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lsdocs-apidoc-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

/// Every page of `items`: its source path and text.
fn render<F: Family>(
    family: F,
    root: &Path,
    items: &Value,
    pages: &Value,
) -> Result<Vec<(String, String)>, String> {
    let mut settings = pages.clone();
    settings["root"] = json!("api");
    let options = json!({"items": items, "private": true, "groups": {"shapes": ["pkg.C"]}});
    let extracted = crate::extraction::Extract {
        items: serde_json::from_value(items.clone()).unwrap(),
        ..Default::default()
    };
    let setup = Setup::with_settings(InitializeParams::default(), options.clone());
    let ctx = context_with_parsers(&crate::plugin(Fake, "0"), &setup, Vec::new());
    let read = Options::read(&options).unwrap();
    let prepared = prepare::items(&family, &read, &extracted, &ctx).unwrap();
    let settings = PageSettings::read(&family, settings.as_object().unwrap()).unwrap();
    let templates = Templates::load(&settings, root)?;
    let (pages, _) = lay_out(&family, &settings, &prepared);
    let chosen: Vec<_> = pages.iter().map(|p| templates.choose(&family, p)).collect();
    let sources: Vec<String> = pages
        .iter()
        .zip(&chosen)
        .map(|(p, c)| format!("{}.{}", p.stem, c.markup.extension()))
        .collect();
    let model = Arc::new(Model::new(&family, &pages, &sources, &prepared));
    let project = Project {
        name: Some("Geo".into()),
        version: None,
    };
    sources
        .into_iter()
        .enumerate()
        .map(|(i, source)| Ok((source, templates.render(&chosen[i], &model, i, &project)?)))
        .collect()
}

fn pkg() -> Value {
    json!([{"kind": "module", "path": ["pkg"], "members": [
        {"kind": "module", "path": ["pkg", "sub"]},
        {"kind": "class", "path": ["pkg", "C"], "construct": "exception"},
        {"kind": "function", "path": ["pkg", "f"], "visibility": "private"},
    ]}])
}

/// What `template`, that of modules, makes of `pkg`.
fn module(test: &str, template: &str, pages: Value) -> Result<String, String> {
    let markup = pages["markup"].as_str().unwrap_or("md").to_owned();
    // Not of the module in it.
    let template = format!("{{% if item.name == 'pkg' %}}{template}{{% endif %}}");
    let root = project(test, &[(&format!("t/module.{markup}.jinja"), &template)]);
    let mut pages = pages;
    pages["templates"] = json!("t");
    let out = render(Single::new(Fake), &root, &pkg(), &pages);
    std::fs::remove_dir_all(root).unwrap();
    Ok(out?.swap_remove(1).1)
}

#[test]
fn auto_writes_the_directive() {
    let rst = json!({"markup": "rst"});
    for (i, (call, md, in_rst)) in [
        (
            "auto(item)",
            "```{fk:auto-module} pkg\n```",
            ".. fk:auto-module:: pkg",
        ),
        (
            "auto(members[1], members=false, summary=true, preset='google')",
            "```{fk:auto-exception} pkg.C\n:no-members:\n:with-summary:\n:dialect-preset: google\n```",
            ".. fk:auto-exception:: pkg.C\n   :no-members:\n   :with-summary:\n   :dialect-preset: google",
        ),
        (
            "auto(members[1], members=true, summary=false, preset=none)",
            "```{fk:auto-exception} pkg.C\n:with-members:\n:no-summary:\n```",
            ".. fk:auto-exception:: pkg.C\n   :with-members:\n   :no-summary:",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let template = format!("{{{{ {call} }}}}");
        let out = module(&format!("auto-md{i}"), &template, json!({}));
        assert_eq!(out.unwrap(), md);
        let out = module(&format!("auto-rst{i}"), &template, rst.clone());
        assert_eq!(out.unwrap(), in_rst);
    }
}

/// Code of any text, in a fence that is longer than those in it.
#[test]
fn code_of_any_name() {
    for (text, md, rst) in [
        ("a", "`a`", "``a``"),
        ("a`b", "``a`b``", "``a`b``"),
        ("`a", "`` `a ``", "```a``"),
        ("a``b", "```a``b```", "``a``b``"),
        ("a`", "`` a` ``", "a\\`"),
        ("a`` b", "```a`` b```", "a\\`\\` b"),
    ] {
        let template = format!("{{{{ code('{text}') }}}}");
        assert_eq!(module("code-md", &template, json!({})).unwrap(), md);
        let out = module("code-rst", &template, json!({"markup": "rst"}));
        assert_eq!(out.unwrap(), rst);
    }
}

#[test]
fn links_and_titles() {
    let template = "{{ link(pages[0]) }}\n{{ item.name | underline('=') }}";
    assert_eq!(
        module("link-md", template, json!({})).unwrap(),
        "[pkg.sub](sub/index.md)\npkg\n==="
    );
    assert_eq!(
        module("link-rst", template, json!({"markup": "rst"})).unwrap(),
        "`pkg.sub <sub/index.rst>`__\npkg\n==="
    );
    // A line as wide as the title is shown.
    for (title, line) in [
        ("gr\u{f6}\u{df}e", 5),
        ("\u{540d}\u{524d}", 4),
        ("e\u{301}", 1),
    ] {
        let template = format!("{{{{ '{title}' | underline('=') }}}}");
        let out = module("underline", &template, json!({})).unwrap();
        assert_eq!(out, format!("{title}\n{}", "=".repeat(line)));
    }
    // An address in the path of a link is none.
    let items = json!([{"kind": "module", "path": ["a@b.c"]}]);
    let pages = json!({"markup": "rst"});
    let out = render(Single::new(Fake), Path::new("."), &items, &pages).unwrap();
    let (doc, _) = lsdocs_parser_rst::parse("x.rst", &out[0].1, None, &crate::syntax(&Fake, false));
    let link = doc.descendants().find_map(|n| match n {
        Node::Link(l) => Some(l.url.clone()),
        _ => None,
    });
    assert_eq!(link.as_deref(), Some("a%40b.c/index.rst"));
    // Up, and to a page beside.
    let root = project(
        "link-up",
        &[
            ("t/exception.md.jinja", "{{ link(item.page) }}"),
            (
                "t/module.md.jinja",
                "{{ link(members[1].page) if members else '' }}",
            ),
        ],
    );
    let pages = json!({"split": "class", "templates": "t"});
    let out = render(Single::new(Fake), &root, &pkg(), &pages).unwrap();
    std::fs::remove_dir_all(root).unwrap();
    assert_eq!(out[1].1, "[pkg.C](C.md)");
    assert_eq!(out[2].1, "[pkg.C](C.md)");
}

#[test]
fn what_a_template_sees() {
    let template = "{{ title }}|{{ domain }}|{{ split }}|{{ project.name }}|{{ project.version }}|\
                    {{ context.x.y }}|{% for m in members %}{{ m.name }} {{ m.construct }} \
                    {{ m.directive }} {{ m.groups | join(',') }} {{ m.private }} \
                    {{ m.page.path if m.page else '-' }};{% endfor %}|\
                    {% for p in pages %}{{ p.path }} {{ p.title }} {{ p.is_module }} \
                    {{ p.item.qualified_name }}{% endfor %}";
    let pages = json!({"context": {"x": {"y": 3}}});
    assert_eq!(
        module("names", template, pages).unwrap(),
        "pkg|fk|module|Geo|None|3|\
         sub module fk:auto-module  False api/pkg/sub/index.md;\
         C exception fk:auto-exception shapes False -;\
         f function fk:auto-function  True -;|\
         api/pkg/sub/index.md pkg.sub True pkg.sub"
    );
}

#[test]
fn problems_name_the_place() {
    for (i, (template, message)) in [
        (
            "a\n\n{{ item.nmae }}",
            "t/module.md.jinja:3: undefined value",
        ),
        ("{{ nope }}", "t/module.md.jinja:1: undefined value"),
        ("a\n{% if %}", "t/module.md.jinja:2: syntax error: "),
        (
            "{{ auto(members[1], preset='nope') }}",
            "t/module.md.jinja:1: invalid operation: `auto`: unknown `preset` `nope`",
        ),
        (
            "{{ auto(members[1], member=true) }}",
            "t/module.md.jinja:1: too many arguments: ",
        ),
        (
            "{{ auto(members[1].page) }}",
            "t/module.md.jinja:1: invalid operation: `auto` takes an item, not none",
        ),
        (
            "{{ link(item) }}",
            "t/module.md.jinja:1: invalid operation: `link` takes a page, not map",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let error = module(&format!("wrong{i}"), template, json!({})).unwrap_err();
        assert!(error.starts_with(message), "{error}");
    }
    let settings = json!({"templates": "gone"});
    let error = render(Single::new(Fake), Path::new("."), &pkg(), &settings).unwrap_err();
    assert!(
        error.starts_with("`pages`: `templates`: cannot read `gone`: "),
        "{error}"
    );
}

/// One that no page uses is read too: an error shows at once. One in an
/// included template is at its place there.
#[test]
fn problems_in_other_templates() {
    let of = |test: &str, files: &[(&str, &str)]| {
        let root = project(test, files);
        let settings = json!({"templates": "t"});
        let error = render(Single::new(Fake), &root, &pkg(), &settings).unwrap_err();
        std::fs::remove_dir_all(root).unwrap();
        error
    };
    let error = of("unused", &[("t/fk/data.md.jinja", "\n{{ }}")]);
    assert!(error.starts_with("t/fk/data.md.jinja:2: "), "{error}");
    let error = of(
        "included",
        &[
            ("t/module.md.jinja", "\n{% include 'x.jinja' %}"),
            ("t/x.jinja", "\n\n\n{{ item.nmae }}"),
        ],
    );
    assert!(error.starts_with("t/x.jinja:4: undefined"), "{error}");
}

#[test]
fn page_of_a_header() {
    let header = |domain: &str, kind: &str| {
        json!([
            {"kind": "module", "construct": "header", "path": ["io.h"], "domain": domain, "members": [
                {"kind": kind, "path": ["open"]},
                {"kind": "namespace", "path": ["io"]},
            ]},
        ])
    };
    // Built in: it, its items, and links to what has a page.
    // (The test family has no directive for a namespace.)
    let page = |items: &Value, settings: Value| {
        let root = project(
            "header-builtin",
            &[("t/module.md.jinja", ""), ("t/module.rst.jinja", "")],
        );
        let out = render(TestFamily, &root, items, &settings).unwrap();
        std::fs::remove_dir_all(root).unwrap();
        out[2].clone()
    };
    let (path, text) = page(&header("c", "function"), json!({"templates": "t"}));
    assert_eq!(path, "api/c/io.h/index.md");
    assert!(
        text.ends_with(
            "# `io.h`\n\n```{c:auto-header} io.h\n:no-members:\n```\n\n\
             - [io](../io/index.md)\n\n\
             ```{c:auto-function} open\n:with-members:\n```\n"
        ),
        "{text}"
    );
    let (_, text) = page(
        &header("c", "function"),
        json!({"templates": "t", "markup": "rst"}),
    );
    assert!(
        text.contains("====\n\n.. c:auto-header:: io.h\n   :no-members:\n\n- "),
        "{text}"
    );
    // A language can have no auto directive for a header.
    let (_, text) = page(&header("tl", "class"), json!({"templates": "t"}));
    assert!(
        text.contains("# `io.h`\n\n- [io](../io/index.md)\n"),
        "{text}"
    );
    let root = project("header", &[("t/tl/header.md.jinja", "{{ auto(item) }}")]);
    let error = render(
        TestFamily,
        &root,
        &header("tl", "class"),
        &json!({"templates": "t"}),
    )
    .unwrap_err();
    std::fs::remove_dir_all(root).unwrap();
    assert_eq!(
        error,
        "t/tl/header.md.jinja:1: invalid operation: `auto`: `io.h` is a header, \
         which has no auto directive; place its `members`"
    );
}

#[test]
fn finest_template_first() {
    let of = |files: &[&str], markup: &str| {
        let texts: Vec<(String, String)> = files
            .iter()
            .map(|f| (format!("t/{f}.jinja"), (*f).to_owned()))
            .collect();
        let files: Vec<(&str, &str)> = texts
            .iter()
            .map(|(f, text)| (f.as_str(), text.as_str()))
            .collect();
        let root = project("lookup", &files);
        let pages = json!({"split": "class", "templates": "t", "markup": markup});
        let out = render(Single::new(Fake), &root, &pkg(), &pages).unwrap();
        std::fs::remove_dir_all(root).unwrap();
        // The exception's page, and the module's.
        [out[2].clone(), out[1].clone()].map(|(source, text)| {
            let extension = source.rsplit('.').next().unwrap_or_default().to_owned();
            let text = text.lines().next().unwrap_or_default().to_owned();
            format!("{extension} {text}")
        })
    };
    let mut files = vec![
        "fk/exception.md",
        "exception.md",
        "class.md",
        "item.md",
        "other.md",
    ];
    for (exception, module) in [
        ("md fk/exception.md", "md item.md"),
        ("md exception.md", "md item.md"),
        ("md class.md", "md item.md"),
        ("md item.md", "md item.md"),
        ("md ---", "md ---"),
    ] {
        assert_eq!(of(&files, "md"), [exception, module]);
        files.remove(0);
    }
    // The other markup, if only that is there.
    assert_eq!(of(&["class.rst"], "md")[0], "rst class.rst");
    assert_eq!(of(&["class.rst", "class.md"], "md")[0], "md class.md");
    assert_eq!(of(&["class.rst", "class.md"], "rst")[0], "rst class.rst");
}

#[test]
fn templates_extend_and_import_others() {
    let root = project(
        "extend",
        &[
            (
                "t/module.md.jinja",
                "{% import 'x.jinja' as x %}{{ x.of(item) }}\n{% include 'builtin/item.md.jinja' %}",
            ),
            ("t/x.jinja", "{% macro of(i) %}{{ auto(i) }}{% endmacro %}"),
        ],
    );
    let out = render(Single::new(Fake), &root, &pkg(), &json!({"templates": "t"})).unwrap();
    std::fs::remove_dir_all(root).unwrap();
    assert!(
        out[1]
            .1
            .starts_with("```{fk:auto-module} pkg\n```\n---\ntitle: \"pkg\""),
        "{}",
        out[1].1
    );
}

/// Names that are markup are shown as they are.
#[test]
fn names_are_no_markup() {
    for name in [
        "__init__", "a*b", "[x]", "_a_", "x|y", "a`b", "`a``b`", "`", "a@b.c", "\u{f6}l",
    ] {
        let items = json!([{"kind": "module", "path": [name], "members": [
            {"kind": "class", "path": [name, name]},
        ]}]);
        for markup in ["md", "rst"] {
            let pages = json!({"split": "class", "markup": markup});
            let out = render(Single::new(Fake), Path::new("."), &items, &pages).unwrap();
            assert_eq!(out.len(), 3);
            for ((source, text), titles) in out.iter().zip([
                ["API".to_owned(), "API".to_owned()],
                [name.to_owned(), name.to_owned()],
                [name.to_owned(), format!("{name}.{name}")],
            ]) {
                let syntax = crate::syntax(&Fake, false);
                let (doc, diagnostics): (Document, _) = if markup == "rst" {
                    lsdocs_parser_rst::parse(source, text, None, &syntax)
                } else {
                    lsdocs_parser_markdown::myst::parse_with_syntax(source, text, &syntax)
                };
                assert!(diagnostics.is_empty(), "{text}\n{diagnostics:?}");
                assert_eq!(doc.metadata["title"], json!(titles[0]), "{text}");
                let heading = doc.descendants().find_map(|n| match n {
                    Node::Heading(h) => Some(plain_text(&h.children)),
                    _ => None,
                });
                assert_eq!(heading.as_deref(), Some(titles[1].as_str()), "{text}");
                if titles[0] == "API" {
                    let link = doc.descendants().find_map(|n| match n {
                        Node::Link(l) => Some(plain_text(&l.children)),
                        _ => None,
                    });
                    assert_eq!(link.as_deref(), Some(name), "{text}");
                }
            }
        }
    }
}
