#![allow(clippy::unwrap_used, clippy::panic)]

mod anchors;
mod copies;
mod dialects;
mod directive_options;
mod doc_headings;
mod doc_nodes;
mod doc_syntax;
mod exports;
mod extraction;
mod group_text;
mod groups;
mod images;
mod other_domains;
mod overloads;
mod pages;
mod pages_layout;
mod pages_templates;
mod parentheses;
mod parts;
mod placed_directives;
mod reexports;
mod signature_links;
mod signed_names;
mod written_names;

use std::path::Path;

use lsdocs_apidoc::{Item, ItemKind};
use lsdocs_plugin_sdk::doctree::{Document, Node, plain_text};
use lsdocs_plugin_sdk::protocol::{Diagnostic, InitializeParams, Severity, SiteInfo};
use lsdocs_plugin_sdk::testing::{TestRun, context_with_parsers, run};
use serde_json::{Value, json};

use super::{
    Alias, Construct, Extracted, Family, Language, RoleDecl, Run, ScopeKind, Single, Vocabulary,
    default_describe, default_signature, family, family_problems, family_syntax, object_type,
    plugin, syntax,
};

/// A language whose items are the plugin's `items` option: the framework
/// tested without an extractor.
#[derive(Clone, Copy)]
struct Fake;

impl Language for Fake {
    fn domain(&self) -> &str {
        "fk"
    }
    fn name(&self) -> &str {
        "Fake"
    }
    fn code_language(&self) -> &str {
        "text"
    }
    fn reexports_are_names(&self) -> bool {
        true
    }
    fn vocabulary(&self) -> Vocabulary {
        Vocabulary {
            constructs: vec![
                Construct::new("function", ItemKind::Function, "function"),
                Construct::new("class", ItemKind::Class, "class"),
                Construct::new("method", ItemKind::Method, "method"),
                Construct::new("attribute", ItemKind::Field, "attribute"),
                Construct::new("property", ItemKind::Property, "property"),
                Construct::new("data", ItemKind::Constant, "data"),
                Construct::new("exception", ItemKind::Class, "exception"),
                Construct::new("type", ItemKind::TypeAlias, "type"),
                Construct::new("module", ItemKind::Module, "module").scope(ScopeKind::Names),
            ],
            scope_directive: Some("current-module".into()),
            roles: vec![
                RoleDecl::new("func", &["function", "method"]),
                RoleDecl::new("meth", &["method", "function"]),
                RoleDecl::new("class", &["class", "exception"]),
                RoleDecl::new("attr", &["attribute", "property", "data"]),
                RoleDecl::new("data", &["data"]),
                RoleDecl::new("mod", &["module"]),
                RoleDecl::new("type", &["type", "class", "exception"]),
                RoleDecl::new("obj", &[]),
            ],
            ..Vocabulary::default()
        }
    }
    fn code_block(&self, block: &mut lsdocs_plugin_sdk::doctree::CodeBlock) {
        if block.language.as_deref() == Some("sample") {
            block.language = Some("fake".into());
        }
    }
    fn extract(&self, options: &Value, _root: &Path, _run: &Run) -> Result<Extracted, String> {
        let items: Vec<Item> =
            serde_json::from_value(options["items"].clone()).map_err(|e| e.to_string())?;
        let groups = options.get("group_docs").cloned().unwrap_or(json!([]));
        Ok(Extracted {
            groups: serde_json::from_value(groups).map_err(|e| e.to_string())?,
            items,
            files: vec!["src/pkg.fk".into()],
            diagnostics: Vec::new(),
        })
    }
}

fn items() -> Value {
    json!([{
        "kind": "module",
        "path": ["pkg"],
        "docs": "The **package**.",
        "members": [
            {
                "kind": "class",
                "path": ["pkg", "Greeter"],
                "bases": ["Base"],
                "docs": "Greets people.",
                "members": [{
                    "kind": "method",
                    "path": ["pkg", "Greeter", "greet"],
                    "signature": {
                        "params": [
                            {"name": "self", "kind": "receiver"},
                            {"name": "name", "ty": "str", "default": "\"you\""}
                        ],
                        "returns": "str"
                    },
                    "docs": "Say hello.\n\nArgs:\n    name: Who, with {fk:func}`helper`.\n\nReturns:\n    str: The greeting.\n"
                }]
            },
            {
                "kind": "function",
                "path": ["pkg", "helper"],
                "signature": {"params": [{"name": "x", "ty": "int"}]},
                "docs": "Helps."
            },
            {
                "kind": "function",
                "path": ["pkg", "_hidden"],
                "visibility": "private"
            },
            {
                "kind": "module",
                "path": ["pkg", "sub"],
                "members": [{"kind": "constant", "path": ["pkg", "sub", "LIMIT"], "ty": "int", "value": "3"}]
            }
        ]
    }])
}

/// Parses `pages` with the plugin's syntax and runs the plugin over them,
/// with the Markdown and reStructuredText parsers for `host/parse`.
async fn build(pages: &[(&str, &str)], options: Value) -> Vec<(Document, Vec<Diagnostic>)> {
    build_run(pages, options).await.documents
}

/// [`build`], with everything the hooks produced.
async fn build_run(pages: &[(&str, &str)], options: Value) -> TestRun {
    build_with(Fake, pages, options).await
}

/// [`build_run`] for `language`.
async fn build_with<L: Language + Copy>(
    language: L,
    pages: &[(&str, &str)],
    options: Value,
) -> TestRun {
    let primary = options["primary"] == true;
    let syntax = syntax(&language, primary);
    build_plugin(plugin(language, "0.0.0"), &syntax, pages, options).await
}

/// Parses `pages` with `syntax` and runs `plugin` over them, with the
/// Markdown and reStructuredText parsers for `host/parse`.
async fn build_plugin(
    plugin: lsdocs_plugin_sdk::Plugin,
    syntax: &lsdocs_plugin_sdk::protocol::Syntax,
    pages: &[(&str, &str)],
    options: Value,
) -> TestRun {
    let documents = pages
        .iter()
        .map(|(source, text)| {
            let (doc, diagnostics) = if source.ends_with(".rst") {
                lsdocs_parser_rst::parse(source, text, None, syntax)
            } else {
                lsdocs_parser_markdown::myst::parse_with_syntax(source, text, syntax)
            };
            assert!(diagnostics.is_empty(), "{source}: {diagnostics:?}");
            doc
        })
        .collect();
    let init = lsdocs_plugin_sdk::Setup::with_settings(
        InitializeParams {
            site: SiteInfo::default(),
            ..InitializeParams::default()
        },
        options,
    );
    let ctx = context_with_parsers(
        &plugin,
        &init,
        vec![
            lsdocs_parser_markdown::myst::plugin(),
            lsdocs_parser_rst::plugin(),
        ],
    );
    run(&plugin, &ctx, documents).await.unwrap()
}

fn find<'a>(doc: &'a Document, id: &str) -> &'a Node {
    doc.descendants()
        .find(|n| match n {
            Node::Section(s) => s.id.as_deref() == Some(id),
            Node::Anchor(a) => a.id == id,
            Node::ObjectTarget(t) => t.id == id,
            _ => false,
        })
        .unwrap_or_else(|| panic!("no {id} in {doc:#?}"))
}

fn codes(node: &Node) -> Vec<String> {
    node.descendants()
        .filter_map(|n| match n {
            Node::CodeBlock(c) => Some(c.value.clone()),
            _ => None,
        })
        .collect()
}

fn links(node: &[Node]) -> Vec<String> {
    node.iter()
        .flat_map(Node::descendants)
        .filter_map(|n| match n {
            Node::Link(l) => Some(format!("{} -> {}", plain_text(&l.children), l.url)),
            _ => None,
        })
        .collect()
}

/// The block of the item at `path`, wherever links to it go.
fn shown_block<'a>(doc: &'a Document, path: &[&str]) -> &'a Node {
    doc.descendants()
        .find(|n| {
            matches!(n, Node::Custom(c) if c.kind == "api-item"
                && c.attrs.get("scope") == Some(&json!(path)))
        })
        .unwrap_or_else(|| panic!("no block for {path:?} in {doc:#?}"))
}

/// The `api-item` block an auto directive placed for the item `id`, where
/// links to it go.
fn block<'a>(doc: &'a Document, id: &str) -> &'a Node {
    doc.descendants()
        .find(|n| {
            matches!(n, Node::Custom(c) if c.kind == "api-item"
                && matches!(c.children.first(), Some(Node::ObjectTarget(t)) if t.id == id))
        })
        .unwrap_or_else(|| panic!("no block for {id} in {doc:#?}"))
}

/// What is below the last signature of `item`, an `api-item`.
fn body(item: &Node) -> &[Node] {
    match item.children().last() {
        Some(Node::Custom(c)) if c.kind == "api-body" => &c.children,
        _ => &[],
    }
}

#[tokio::test]
async fn auto_shows_signatures_and_doc_sections() {
    let md = "```{fk:auto-module} pkg\n:no-members:\n```\n\n\
              ```{fk:auto-class} pkg.Greeter\n```\n\n\
              ```{fk:auto-function} pkg.helper\n```\n\n\
              ```{fk:auto-data} pkg.sub.LIMIT\n```\n";
    let out = build(
        &[("guide.md", md)],
        json!({"items": items(), "doc_style": "google"}),
    )
    .await;
    let (page, diagnostics) = &out[0];
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    // The module's doc comment, parsed as Markdown.
    assert!(
        block(page, "fk.pkg")
            .descendants()
            .any(|n| matches!(n, Node::Strong(s) if plain_text(&s.children) == "package"))
    );
    assert_eq!(
        codes(block(page, "fk.pkg.Greeter"))[0],
        "class Greeter(Base)"
    );
    let greet = block(page, "fk.pkg.Greeter.greet");
    assert_eq!(codes(greet), ["greet(self, name: str = \"you\") -> str"]);
    let text = plain_text(greet.children());
    assert!(
        text.contains("Parameters") && text.contains("Who, with"),
        "{text}"
    );
    assert!(
        text.contains("Returns") && text.contains("The greeting."),
        "{text}"
    );
    // The reference in the docstring resolves from the method's scope.
    assert_eq!(links(greet.children()), ["helper() -> #fk.pkg.helper"]);
    assert_eq!(codes(block(page, "fk.pkg.sub.LIMIT")), ["LIMIT: int = 3"]);
}

#[tokio::test]
async fn private_items_need_private() {
    let md = "```{fk:auto-function} pkg._hidden\n```\n";
    let out = build(&[("guide.md", md)], json!({"items": items()})).await;
    let messages: Vec<&str> = out[0].1.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        messages,
        ["fk:auto-function: no item named \"pkg._hidden\""]
    );
    let out = build(
        &[("guide.md", md)],
        json!({"items": items(), "private": true}),
    )
    .await;
    block(&out[0].0, "fk.pkg._hidden");
}

#[tokio::test]
async fn hand_written_descriptions_auto_and_references() {
    let rst = ".. fk:module:: pkg\n\n\
               .. fk:function:: local(x: int) -> int\n\n   \
               Does *things*. See :fk:func:`helper` and :fk:class:`~pkg.Greeter`.\n\n\
               .. fk:auto-function:: helper\n\n\
               Also :fk:func:`local`, :fk:obj:`the greeter <Greeter>` and :fk:func:`missing`.\n";
    let md = "```{fk:current-module} pkg\n```\n\n\
              ```{fk:class} Other(Greeter)\nSee {fk:meth}`greet`.\n```\n";
    let api = "```{fk:auto-class} pkg.Greeter\n```\n";
    let out = build(
        &[("guide/a.rst", rst), ("b.md", md), ("api.md", api)],
        json!({"items": items()}),
    )
    .await;
    let (a, diagnostics) = out.iter().find(|(d, _)| d.source == "guide/a.rst").unwrap();
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    find(a, "fk.pkg.local");
    let all_codes: Vec<String> = a.children.iter().flat_map(codes).collect();
    assert_eq!(all_codes, ["local(x: int) -> int", "helper(x: int)"]);
    assert_eq!(
        links(&a.children),
        [
            "helper() -> #fk.pkg.helper",
            "Greeter -> ../api.md#fk.pkg.Greeter",
            "local() -> #fk.pkg.local",
            "the greeter -> ../api.md#fk.pkg.Greeter",
        ]
    );
    // Not found: shown as code, no warning (as Sphinx without nitpicky).
    assert!(
        a.descendants()
            .any(|n| matches!(n, Node::InlineCode(c) if c.value == "missing()"))
    );
    // `currentmodule` makes no anchor; the class is described in it, and
    // its content resolves from the class.
    let (b, diagnostics) = out.iter().find(|(d, _)| d.source == "b.md").unwrap();
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert!(
        !b.descendants()
            .any(|n| matches!(n, Node::Anchor(x) if x.id == "fk.pkg"))
    );
    find(b, "fk.pkg.Other");
    assert_eq!(
        links(&b.children),
        ["greet() -> api.md#fk.pkg.Greeter.greet"]
    );
    // Hand-written items can be referenced from any page: the index has
    // them.
    let a_md = "{fk:func}`pkg.local`\n";
    let out = build(
        &[("guide/a.rst", rst), ("c.md", a_md)],
        json!({"items": items()}),
    )
    .await;
    let (c, _) = out.iter().find(|(d, _)| d.source == "c.md").unwrap();
    assert_eq!(
        links(&c.children),
        ["pkg.local() -> guide/a.rst#fk.pkg.local"]
    );
}

#[tokio::test]
async fn problems_are_warnings() {
    let out = build(
        &[(
            "a.md",
            "```{fk:auto-function} nothing\n```\n\n```{fk:function} (x)\n```\n",
        )],
        json!({"items": items()}),
    )
    .await;
    let (_, diagnostics) = out.iter().find(|(d, _)| d.source == "a.md").unwrap();
    let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "fk:function: cannot read the signature \"(x)\"",
            "fk:auto-function: no item named \"nothing\""
        ]
    );
}

#[test]
fn signatures_round_trip() {
    let item = default_describe(
        ItemKind::Function,
        "mod.run<T>(self, x: Callable[[int], str] = f, *rest, **kw) -> list[T]",
        &["pkg".to_owned()],
        ".",
    )
    .unwrap();
    assert_eq!(item.path, ["pkg", "mod", "run"]);
    assert_eq!(
        default_signature(&item, "."),
        "run<T>(self, x: Callable[[int], str] = f, *rest, **kw) -> list[T]"
    );
    let field = default_describe(ItemKind::Constant, "LIMIT: int = 3", &[], ".").unwrap();
    assert_eq!(default_signature(&field, "."), "LIMIT: int = 3");
    let class = default_describe(ItemKind::Class, "Map<K, V>(Base, Other)", &[], ".").unwrap();
    assert_eq!(
        default_signature(&class, "."),
        "class Map<K, V>(Base, Other)"
    );
    let rust = default_describe(ItemKind::Function, "a::b(f: fn() -> u8)", &[], "::").unwrap();
    assert_eq!(rust.path, ["a", "b"]);
    assert_eq!(
        rust.signature.unwrap().params[0].ty.as_deref(),
        Some("fn() -> u8")
    );
    assert!(default_describe(ItemKind::Function, "(x)", &[], ".").is_none());
}

#[tokio::test]
async fn primary_domain_roles_have_no_prefix() {
    let out = build(
        &[
            ("a.rst", "See :func:`pkg.helper`.\n"),
            ("guide.md", &placing("pkg.helper")),
        ],
        json!({"items": items(), "primary": true}),
    )
    .await;
    let (a, _) = out.iter().find(|(d, _)| d.source == "a.rst").unwrap();
    assert_eq!(
        links(&a.children),
        ["pkg.helper() -> guide.md#fk.pkg.helper"]
    );
}

#[test]
fn unknown_settings_are_errors() {
    let dir = std::env::temp_dir().join(format!("lsdocs-apidoc-keys-{}", std::process::id()));
    let settings = dir.join("lsdocs/fk/settings.toml");
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    std::fs::write(&settings, "private = true\nouptut = \"x\"\n").unwrap();
    let params = InitializeParams {
        config: lsdocs_plugin_sdk::protocol::ConfigInfo {
            dir: dir.to_string_lossy().into_owned(),
            name: "fk".into(),
        },
        ..InitializeParams::default()
    };
    let err = plugin(Fake, "0.0.0").setup(&params).unwrap_err();
    std::fs::write(&settings, "private = true\n").unwrap();
    let ok = plugin(Fake, "0.0.0").setup(&params);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(err.contains("`ouptut`"), "{err}");
    assert!(ok.is_ok(), "{ok:?}");
}

/// The `link-targets` of `run`: name, page and anchor.
fn link_targets(run: &TestRun) -> Vec<(String, String, String)> {
    run.entries("link-targets")
        .into_iter()
        .map(|e| {
            let v = e.value;
            let s = |v: &Value| v.as_str().unwrap_or_default().to_owned();
            (
                s(&v["name"]),
                s(&v["target"]["document"]),
                s(&v["target"]["anchor"]),
            )
        })
        .collect()
}

/// A page placing `name` as a function.
fn placing(name: &str) -> String {
    format!("```{{fk:auto-function}} {name}\n```\n")
}

#[tokio::test]
async fn writes_no_documents() {
    let out = build_run(
        &[("guide.md", &placing("pkg.helper"))],
        json!({"items": items()}),
    )
    .await;
    let sources: Vec<&str> = out
        .documents
        .iter()
        .map(|(d, _)| d.source.as_str())
        .collect();
    assert_eq!(sources, ["guide.md"]);
}

#[test]
fn removed_settings_are_errors() {
    let dir = std::env::temp_dir().join(format!("lsdocs-apidoc-removed-{}", std::process::id()));
    let setup = |name: &str, text: &str| {
        let settings = dir.join(format!("lsdocs/{name}/settings.toml"));
        std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
        std::fs::write(&settings, text).unwrap();
        let params = InitializeParams {
            config: lsdocs_plugin_sdk::protocol::ConfigInfo {
                dir: dir.to_string_lossy().into_owned(),
                name: name.into(),
            },
            ..InitializeParams::default()
        };
        if name == "tf" {
            family(TestFamily, "0.0.0").setup(&params).map(|_| ())
        } else {
            plugin(Fake, "0.0.0").setup(&params).map(|_| ())
        }
    };
    let results: Vec<_> = [
        ("fk", "generate = true\n", "`generate`"),
        ("fk", "output = \"api\"\n", "`output`"),
        ("fk", "title = \"API\"\n", "`title`"),
        ("tf", "[c]\noutput = \"api\"\n", "`c`"),
    ]
    .into_iter()
    .map(|(name, text, named)| (setup(name, text), named))
    .collect();
    let _ = std::fs::remove_dir_all(&dir);
    for (result, named) in results {
        let err = result.unwrap_err();
        assert!(err.contains(named), "{err}");
    }
}

#[tokio::test]
async fn placed_item_is_a_link_target() {
    let out = build_run(
        &[("guide.md", &placing("pkg.helper"))],
        json!({"items": items()}),
    )
    .await;
    assert_eq!(
        link_targets(&out),
        [(
            "pkg.helper".to_owned(),
            "guide.md".to_owned(),
            "fk.pkg.helper".to_owned()
        )]
    );
}

#[tokio::test]
async fn unplaced_item_is_no_link_target() {
    let md = format!(
        "{}\nSee {{fk:func}}`pkg.Greeter.greet`.\n",
        placing("pkg.helper")
    );
    let out = build(&[("guide.md", &md)], json!({"items": items()})).await;
    let p = pending(&out[0].0);
    assert_eq!(p.target, "pkg.Greeter.greet");
}

#[tokio::test]
async fn item_placed_twice_warns() {
    let page = placing("pkg.helper");
    let out = build_run(
        &[("a.md", &page), ("b.md", &page)],
        json!({"items": items()}),
    )
    .await;
    let warnings: Vec<(Option<&str>, &str)> = out
        .project_diagnostics
        .iter()
        .map(|d| (d.source.as_deref(), d.message.as_str()))
        .collect();
    assert_eq!(
        warnings,
        [(
            Some("b.md"),
            "`fk:auto-function`: `pkg.helper` is already placed on `a.md`"
        )]
    );
    assert_eq!(link_targets(&out)[0].1, "a.md");
}

#[tokio::test]
async fn item_placed_twice_on_one_page_warns() {
    let page = format!("{}\n{}", placing("pkg.helper"), placing("pkg.helper"));
    let out = build_run(&[("a.md", &page)], json!({"items": items()})).await;
    let warnings: Vec<(Option<&str>, &str)> = out
        .project_diagnostics
        .iter()
        .map(|d| (d.source.as_deref(), d.message.as_str()))
        .collect();
    assert_eq!(
        warnings,
        [(
            Some("a.md"),
            "`fk:auto-function`: `pkg.helper` is already placed on `a.md`"
        )]
    );
    assert_eq!(link_targets(&out).len(), 1);
}

#[tokio::test]
async fn members_are_placed_with_their_parent() {
    let md = "```{fk:auto-class} pkg.Greeter\n```\n";
    let out = build_run(&[("guide.md", md)], json!({"items": items()})).await;
    let names: Vec<(String, String)> = link_targets(&out)
        .into_iter()
        .map(|(name, page, _)| (name, page))
        .collect();
    assert_eq!(
        names,
        [
            ("pkg.Greeter".to_owned(), "guide.md".to_owned()),
            ("pkg.Greeter.greet".to_owned(), "guide.md".to_owned()),
        ]
    );
    // Without members, only the class.
    let md = "```{fk:auto-class} pkg.Greeter\n:no-members:\n```\n";
    let out = build_run(&[("guide.md", md)], json!({"items": items()})).await;
    assert_eq!(link_targets(&out).len(), 1);
}

/// The one `PendingReference` in `doc`.
fn pending(doc: &Document) -> &lsdocs_plugin_sdk::doctree::PendingReference {
    let found: Vec<_> = doc
        .descendants()
        .filter_map(|n| match n {
            Node::PendingReference(p) => Some(p),
            _ => None,
        })
        .collect();
    assert_eq!(found.len(), 1, "{doc:#?}");
    found[0]
}

#[tokio::test]
async fn missing_role_target_is_a_pending_reference() {
    let rst = ".. fk:module:: pkg

See :fk:func:`os.path.join`.
";
    let out = build(&[("a.rst", rst)], json!({"items": items()})).await;
    let (a, diagnostics) = &out[0];
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let p = pending(a);
    assert_eq!(
        (p.domain.as_str(), p.role.as_str(), p.target.as_str()),
        ("fk", "func", "os.path.join")
    );
    assert_eq!(p.scope, ["pkg"]);
    assert!(!p.explicit);
    assert!(
        matches!(&p.children[..], [Node::InlineCode(c)] if c.value == "os.path.join()"),
        "{p:?}"
    );
}

#[tokio::test]
async fn titled_missing_reference_is_explicit() {
    let rst = "See :fk:func:`the joiner <os.path.join>`.
";
    let out = build(&[("a.rst", rst)], json!({"items": items()})).await;
    let p = pending(&out[0].0);
    assert!(p.explicit);
    assert_eq!(p.target, "os.path.join");
    assert_eq!(plain_text(&p.children), "the joiner");
}

#[tokio::test]
async fn items_get_object_targets() {
    let out = build(
        &[("guide.md", &placing("pkg.helper"))],
        json!({"items": items()}),
    )
    .await;
    let (guide, _) = &out[0];
    // First in the item's block.
    let Node::ObjectTarget(t) = find(guide, "fk.pkg.helper") else {
        panic!("{guide:#?}")
    };
    assert_eq!(t.id, "fk.pkg.helper");
    assert_eq!(
        (t.domain.as_str(), t.kind.as_str(), t.name.as_str()),
        ("fk", "function", "pkg.helper")
    );
    assert_eq!(t.display, None);
    // Hand-written descriptions too.
    let rst = ".. fk:module:: pkg

.. fk:function:: local(x: int) -> int
";
    let out = build(&[("a.rst", rst)], json!({"items": items()})).await;
    let (a, _) = out.iter().find(|(d, _)| d.source == "a.rst").unwrap();
    assert!(matches!(find(a, "fk.pkg"), Node::ObjectTarget(t) if t.kind == "module"));
    assert!(matches!(find(a, "fk.pkg.local"), Node::ObjectTarget(t) if t.name == "pkg.local"));
}

/// The hook declarations and definitions, as written down in the PR
/// description.
#[test]
fn declares_hooks() {
    let plugin = plugin(Fake, "0.0.0");
    let setup = lsdocs_plugin_sdk::testing::setup(&plugin, InitializeParams::default());
    let capabilities = plugin.capabilities_for(&setup);
    let all_directives = [
        "function",
        "auto-function",
        "class",
        "auto-class",
        "method",
        "auto-method",
        "attribute",
        "auto-attribute",
        "property",
        "auto-property",
        "data",
        "auto-data",
        "exception",
        "auto-exception",
        "type",
        "auto-type",
        "module",
        "auto-module",
        "auto-group",
        "current-module",
    ]
    .map(|d| format!("fk:{d}"));
    let described = json!({"collection": {
        "name": "apidoc-fk-described",
        "shape": {"record": {"domain": "string", "path": {"list": "string"}, "kind": "any", "construct": {"optional": "string"}}}
    }});
    let index = json!({"collection": {
        "name": "apidoc-fk-index",
        "shape": {"record": {"index": "any", "extracted": "any", "items": "any", "syntax": "any", "parsed": "any",
            "groups": "any", "laid_out": "any", "owners": "any", "names": "any", "anchors": "any", "in_place": "any"}}
    }});
    let placed = json!({"collection": {
        "name": "apidoc-fk-placed",
        "shape": {"record": {
            "domain": "string",
            "name": "string",
            "construct": "string",
            "group": "boolean",
            "within": {"optional": {"list": "string"}},
            "within_anchor": {"optional": "string"},
            "within_text": {"optional": "string"},
            "scope": {"list": "string"},
            "members": {"optional": "boolean"},
            "preset": "any",
            "summary": {"optional": "boolean"},
            "text": {"optional": "boolean"},
            "generated": "boolean",
            "span": "any"
        }}
    }});
    let reading: Vec<Value> = all_directives
        .iter()
        .map(|d| json!({"directive": d}))
        .collect();
    let link_targets = json!({"collection": {
        "name": "link-targets",
        "shape": {"record": {
            "domain": "string",
            "kind": "string",
            "name": "string",
            "target": "target",
            "title": {"optional": "inline"},
            "priority": {"optional": "integer"}
        }}
    }});
    let link_roles = json!({"collection": {
        "name": "link-roles",
        "shape": {"record": {
            "domain": "string",
            "role": "string",
            "kinds": {"list": "string"},
            "domains": {"list": "string"}
        }}
    }});
    let static_files = json!({"collection": {
        "name": "static-files",
        "shape": {"record": {"path": "output-path"}}
    }});
    let files = json!({"collection": {
        "name": "files",
        "shape": {"record": {
            "path": "output-path",
            "content": "file",
            "base": {"optional": {"enum": ["outside"]}}
        }}
    }});
    let mut placing = reading.clone();
    placing.push(index.clone());
    let mut applying = vec![json!({"role": "fk:*"})];
    applying.extend(
        [
            "func", "meth", "class", "attr", "data", "mod", "type", "obj",
        ]
        .map(|r| json!({"role": r})),
    );
    applying.extend([
        json!({"node": "custom:api-item"}),
        json!({"node": "custom:api-scope"}),
        json!({"node": "custom:api-mention"}),
        index.clone(),
    ]);
    assert_eq!(
        serde_json::to_value(&capabilities.hooks).unwrap(),
        json!([
            {
                "id": "pages",
                "scope": "project",
                "stage": "generate",
                "reads": [],
                "writes": [{"documents": {}}],
            },
            {
                "id": "collect",
                "scope": "document",
                "stage": "generate",
                "priority": 700,
                "reads": reading,
                "writes": [described, placed]
            },
            {
                "id": "generate",
                "scope": "project",
                "stage": "generate",
                "priority": 800,
                "reads": [described, placed],
                "writes": [index, link_targets, link_roles, static_files, files]
            },
            {
                "id": "place",
                "scope": "document",
                "stage": "draft",
                "reads": placing,
                "writes": [{"node": "*"}]
            },
            {
                "id": "apply",
                "scope": "document",
                "stage": "edit",
                "priority": 300,
                "reads": applying,
                "writes": [
                    {"node": "link"},
                    {"node": "pending_reference"},
                    {"node": "inline_code"},
                    {"node": "text"},
                    {"node": "custom:api-scope"},
                    {"node": "custom:api-mention"}
                ]
            }
        ])
    );
    assert!(capabilities.cache.is_some());
    let defines = serde_json::to_value(&capabilities.defines).unwrap();
    assert_eq!(
        defines["nodes"],
        json!([
            {"name": "custom:api-item", "override": true},
            {"name": "custom:api-scope", "override": true},
            {"name": "custom:api-mention", "override": true},
            {"name": "custom:api-signature", "override": true},
            {"name": "custom:api-body", "override": true},
            {"name": "custom:api-field", "override": true}
        ])
    );
    // The directives and roles are the syntax the legacy declaration gave
    // (`syntax()`), none an override.
    let names = |items: &Value| -> Vec<String> {
        items
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["name"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(names(&defines["directives"]), all_directives);
    let roles = [
        "fk:func", "fk:meth", "fk:class", "fk:attr", "fk:data", "fk:mod", "fk:type", "fk:obj",
    ];
    assert_eq!(names(&defines["roles"]), roles);
    let legacy = syntax(&Fake, false);
    let definitions = |items: &Value| -> Vec<Value> { items.as_array().unwrap().clone() };
    assert_eq!(
        definitions(&defines["directives"]),
        serde_json::to_value(&legacy.directives)
            .unwrap()
            .as_array()
            .unwrap()
            .clone()
    );
    assert_eq!(
        definitions(&defines["roles"]),
        serde_json::to_value(&legacy.roles)
            .unwrap()
            .as_array()
            .unwrap()
            .clone()
    );

    // With `primary`, the roles without their prefix too.
    let setup = lsdocs_plugin_sdk::Setup::with_settings(
        InitializeParams::default(),
        json!({"primary": true}),
    );
    let defines = serde_json::to_value(plugin.capabilities_for(&setup).defines).unwrap();
    let mut both: Vec<&str> = roles.to_vec();
    both.extend([
        "func", "meth", "class", "attr", "data", "mod", "type", "obj",
    ]);
    assert_eq!(names(&defines["roles"]), both);
}

/// The items a page describes by hand are found from pages `collect` is
/// not sent (no object or module directive): their roles, and `auto`.
#[tokio::test]
async fn pages_collect_is_not_sent_still_resolve() {
    let described = ".. fk:module:: pkg\n\n.. fk:function:: local(x: int) -> int\n";
    let roles = "See {fk:func}`pkg.local` and {fk:func}`pkg.helper`.\n";
    let auto = "```{fk:auto-function} pkg.helper\n```\n";
    let out = build(
        &[("a.rst", described), ("b.md", roles), ("c.md", auto)],
        json!({"items": items()}),
    )
    .await;
    let (b, diagnostics) = out.iter().find(|(d, _)| d.source == "b.md").unwrap();
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(
        links(&b.children),
        [
            "pkg.local() -> a.rst#fk.pkg.local",
            "pkg.helper() -> c.md#fk.pkg.helper"
        ]
    );
    let (c, diagnostics) = out.iter().find(|(d, _)| d.source == "c.md").unwrap();
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    find(c, "fk.pkg.helper");
    let all: Vec<String> = c.children.iter().flat_map(codes).collect();
    assert_eq!(all, ["helper(x: int)"]);
}

/// `generate` adds every item a page describes or places to
/// `link-targets`, for the site's resolver.
#[tokio::test]
async fn items_are_link_targets() {
    let plugin = plugin(Fake, "0.0.0");
    let init = lsdocs_plugin_sdk::Setup::with_settings(
        InitializeParams::default(),
        json!({"items": items()}),
    );
    let ctx = context_with_parsers(
        &plugin,
        &init,
        vec![
            lsdocs_parser_markdown::myst::plugin(),
            lsdocs_parser_rst::plugin(),
        ],
    );
    let syntax = syntax(&Fake, false);
    let (doc, _) = lsdocs_parser_rst::parse(
        "a.rst",
        ".. fk:module:: other\n\n.. fk:function:: local(x)\n",
        None,
        &syntax,
    );
    let (guide, _) = lsdocs_parser_markdown::myst::parse_with_syntax(
        "guide.md",
        "```{fk:auto-module} pkg\n```\n\n```{fk:auto-module} pkg.sub\n```\n",
        &syntax,
    );
    let run = lsdocs_plugin_sdk::testing::run(&plugin, &ctx, vec![doc, guide])
        .await
        .unwrap();
    let targets: Vec<Value> = run
        .entries("link-targets")
        .into_iter()
        .map(|e| {
            let v = e.value;
            json!([
                v["kind"],
                v["name"],
                v["target"]["document"],
                v["target"]["anchor"]
            ])
        })
        .collect();
    let expect =
        |kind: &str, name: &str, page: &str| json!([kind, name, page, format!("fk.{name}")]);
    assert_eq!(
        targets,
        [
            expect("module", "other", "a.rst"),
            expect("function", "other.local", "a.rst"),
            expect("module", "pkg", "guide.md"),
            expect("class", "pkg.Greeter", "guide.md"),
            expect("method", "pkg.Greeter.greet", "guide.md"),
            expect("function", "pkg.helper", "guide.md"),
            expect("module", "pkg.sub", "guide.md"),
            expect("data", "pkg.sub.LIMIT", "guide.md"),
        ]
    );
}

/// A module whose one function has `docs` at `lines` of `src/pkg.fk`.
fn located(docs: &str, lines: &[Vec<u32>]) -> Value {
    let members: Vec<Value> = lines
        .iter()
        .enumerate()
        .map(|(i, at)| {
            json!({
                "kind": "function",
                "path": ["pkg", format!("f{i}")],
                "docs": docs,
                "docs_map": lsdocs_apidoc::docs_map_of_lines(docs, at),
                "location": {"file": "src/pkg.fk", "line": 1},
            })
        })
        .collect();
    json!([{"kind": "module", "path": ["pkg"], "members": members}])
}

/// The lint diagnostics of `out`: code, source and span start.
fn lint(out: &TestRun) -> Vec<(String, String, u32)> {
    out.documents
        .iter()
        .flat_map(|(_, d)| d)
        .chain(&out.project_diagnostics)
        .filter(|d| d.lint)
        .map(|d| {
            (
                d.code.clone().unwrap_or_default(),
                d.source.clone().unwrap_or_default().replace('\\', "/"),
                d.span.map_or(0, |s| s.start),
            )
        })
        .collect()
}

#[tokio::test]
async fn doc_pieces_are_located_fragments() {
    let docs = "Use see:fk:func:`helper` here.";
    let out = build_run(
        &[("guide.md", &placing("pkg.f0"))],
        json!({"items": located(docs, &[vec![42]]), "doc_format": "rst"}),
    )
    .await;
    let found = lint(&out);
    assert_eq!(found.len(), 1, "{out:?}");
    assert_eq!(found[0].0, "role-glued-to-text");
    assert!(found[0].1.ends_with("src/pkg.fk"), "{found:?}");
    assert_eq!(found[0].2, 42 + 7);
    let fixes: usize = out
        .documents
        .iter()
        .flat_map(|(_, d)| d)
        .map(|d| d.fixes.len())
        .sum();
    assert_eq!(fixes, 0);
}

#[tokio::test]
async fn unlocated_docs_are_not_linted() {
    let docs = "Use see:fk:func:`helper` here.";
    let out = build_run(
        &[("guide.md", &placing("pkg.f0"))],
        json!({"items": located(docs, &[vec![]]), "doc_format": "rst"}),
    )
    .await;
    assert!(lint(&out).is_empty(), "{out:?}");
}

#[tokio::test]
async fn same_text_two_places() {
    let docs = "Use see:fk:func:`helper` here.";
    let page = format!("{}\n{}", placing("pkg.f0"), placing("pkg.f1"));
    let out = build_run(
        &[("guide.md", &page)],
        json!({"items": located(docs, &[vec![42], vec![90]]), "doc_format": "rst"}),
    )
    .await;
    let mut starts: Vec<u32> = lint(&out).into_iter().map(|f| f.2).collect();
    starts.sort_unstable();
    assert_eq!(starts, [49, 97]);
}

#[tokio::test]
async fn submodule_findings_are_reported_once() {
    let docs = "Use see:fk:func:`helper` here.";
    let items = json!([{
        "kind": "module",
        "path": ["pkg"],
        "members": [{
            "kind": "module",
            "path": ["pkg", "sub"],
            "docs": docs,
            "docs_map": lsdocs_apidoc::docs_map_of_lines(docs, &[42]),
            "location": {"file": "src/pkg/sub.fk", "line": 1},
        }],
    }]);
    // A module's block leaves its submodules out: they have their own.
    let md = "```{fk:auto-module} pkg\n```\n\n```{fk:auto-module} pkg.sub\n```\n";
    let out = build_run(
        &[("guide.md", md)],
        json!({"items": items, "doc_format": "rst"}),
    )
    .await;
    assert_eq!(lint(&out).len(), 1, "{:?}", lint(&out));
}

#[test]
fn located_parser_errors_are_warnings() {
    let error = Diagnostic {
        severity: Severity::Error,
        message: "SEVERE".into(),
        ..Diagnostic::default()
    };
    assert_eq!(crate::render::located(error).severity, Severity::Warning);
    let lint = Diagnostic {
        severity: Severity::Error,
        lint: true,
        ..Diagnostic::default()
    };
    assert_eq!(crate::render::located(lint).severity, Severity::Error);
}

#[test]
fn origin_paths_use_forward_slashes() {
    use crate::render::origin_path;
    assert_eq!(
        origin_path(Some("C:/proj"), "src/pkg/__init__.py"),
        "C:/proj/src/pkg/__init__.py"
    );
    assert_eq!(origin_path(Some("/proj/"), "src/a.rs"), "/proj/src/a.rs");
    // Elsewhere, a `\` may be part of a name.
    if cfg!(windows) {
        assert_eq!(
            origin_path(Some("C:\\proj\\"), "src\\a.rs"),
            "C:/proj/src/a.rs"
        );
    } else {
        assert_eq!(origin_path(Some("/proj"), "a\\b.rs"), "/proj/a\\b.rs");
    }
    assert_eq!(origin_path(Some("/proj"), "/abs/a.rs"), "/abs/a.rs");
    assert_eq!(origin_path(None, "src/a.rs"), "src/a.rs");
}

/// Every declared directive, role and directive option has a description,
/// for editors' completion menus and hovers.
#[test]
fn declarations_have_descriptions() {
    fn missing(description: Option<&String>) -> bool {
        description.is_none_or(|d| d.trim().is_empty())
    }
    let defines = crate::defines(syntax(&Fake, true));
    let mut absent = Vec::new();
    for directive in &defines.directives {
        let syntax = &directive.syntax;
        if missing(syntax.description.as_ref()) {
            absent.push(syntax.name.clone());
        }
        for (name, option) in &syntax.options {
            if missing(option.description.as_ref()) {
                absent.push(format!("{}:{name}", syntax.name));
            }
        }
    }
    for role in &defines.roles {
        if missing(role.syntax.description.as_ref()) {
            absent.push(format!("role {}", role.syntax.name));
        }
    }
    assert!(absent.is_empty(), "no description: {}", absent.join(", "));
}

/// A language with a small vocabulary of its own: a scope construct, a
/// page construct, a construct sharing its kind with none, aliases, a
/// domain alias and a fallback domain. Its items are the `items` option.
#[derive(Clone, Copy)]
struct Tl;

impl Language for Tl {
    fn domain(&self) -> &str {
        "tl"
    }
    fn name(&self) -> &str {
        "Test"
    }
    fn code_language(&self) -> &str {
        "text"
    }
    fn extract(&self, options: &Value, root: &Path, run: &Run) -> Result<Extracted, String> {
        Fake.extract(options, root, run)
    }
    fn vocabulary(&self) -> Vocabulary {
        Vocabulary {
            constructs: vec![
                Construct::new("module", ItemKind::Module, "module").scope(ScopeKind::Names),
                Construct::new("class", ItemKind::Class, "class"),
                Construct::new("class-method", ItemKind::Method, "classmethod"),
                Construct::new("header", ItemKind::Module, "header")
                    .scope(ScopeKind::Page)
                    .no_auto(),
            ],
            scope_directive: Some("current-module".into()),
            roles: vec![RoleDecl::new("func", &["function", "classmethod"])],
            aliases: vec![
                Alias::directive("classmethod", "class-method"),
                Alias::role("meth", "func"),
            ],
            domain_alias: Some("tla".into()),
            fallback: vec!["c".into()],
        }
    }
}

#[test]
fn declares_exactly_the_vocabulary() {
    let syntax = syntax(&Tl, false);
    let mut directives: Vec<String> = syntax.directives.iter().map(|d| d.name.clone()).collect();
    directives.sort();
    let mut expected: Vec<String> = [
        "module",
        "auto-module",
        "class",
        "auto-class",
        "class-method",
        "auto-class-method",
        "auto-group",
        "header",
        "current-module",
        "classmethod",
    ]
    .iter()
    .flat_map(|n| [format!("tl:{n}"), format!("tla:{n}")])
    .collect();
    expected.sort();
    assert_eq!(directives, expected);
    let mut roles: Vec<String> = syntax.roles.iter().map(|r| r.name.clone()).collect();
    roles.sort();
    assert_eq!(roles, ["tl:func", "tl:meth", "tla:func", "tla:meth"]);
}

#[test]
fn aliases_name_their_canonical() {
    let syntax = syntax(&Tl, false);
    let alias = syntax
        .directives
        .iter()
        .find(|d| d.name == "tl:classmethod")
        .unwrap();
    assert!(
        alias
            .description
            .as_deref()
            .unwrap()
            .contains("`tl:class-method`"),
        "{alias:?}"
    );
    let role = syntax.roles.iter().find(|r| r.name == "tl:meth").unwrap();
    assert!(role.description.as_deref().unwrap().contains("`tl:func`"));
}

#[test]
fn object_type_prefers_construct() {
    assert_eq!(
        object_type(&Tl, &ItemKind::Method, Some("class-method")),
        "classmethod"
    );
    assert_eq!(object_type(&Tl, &ItemKind::Method, None), "classmethod");
    assert_eq!(object_type(&Tl, &ItemKind::Package, None), "module");
}

/// The object targets of `doc`: id and kind.
fn targets(doc: &Document) -> Vec<(String, String)> {
    doc.descendants()
        .filter_map(|n| match n {
            Node::ObjectTarget(t) => Some((t.id.clone(), t.kind.clone())),
            _ => None,
        })
        .collect()
}
/// The page `rst` built with [`Tl`], without extracted items.
/// The pages `rst` and `md` built with [`Tl`], without generated items.
async fn tl_page(rst: &str) -> (Document, Vec<Diagnostic>) {
    build_with(Tl, &[("a.rst", rst)], json!({"items": []}))
        .await
        .documents
        .into_iter()
        .find(|(d, _)| d.source == "a.rst")
        .unwrap()
}

#[tokio::test]
async fn alias_directive_behaves_as_canonical() {
    let (alias, _) = tl_page(".. tl:class:: C\n\n   .. tl:classmethod:: m()\n").await;
    let (canonical, _) = tl_page(".. tl:class:: C\n\n   .. tl:class-method:: m()\n").await;
    assert_eq!(targets(&alias), targets(&canonical));
    assert!(targets(&alias).contains(&("tl.C.m".into(), "classmethod".into())));
}

#[tokio::test]
async fn domain_alias_prefix_works() {
    let (doc, diagnostics) = tl_page(".. tla:class:: C\n").await;
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(targets(&doc), [("tl.C".to_owned(), "class".to_owned())]);
}

#[tokio::test]
async fn scope_with_content_ends_with_the_block() {
    let (doc, _) =
        tl_page(".. tl:module:: a\n\n   .. tl:class:: X\n\n.. tl:class:: Y\n\nSee :tl:func:`f`.\n")
            .await;
    let ids: Vec<String> = targets(&doc).into_iter().map(|(id, _)| id).collect();
    assert_eq!(ids, ["tl.a", "tl.a.X", "tl.Y"]);
    // A reference after the block is not in `a`.
    let pending = doc
        .descendants()
        .find_map(|n| match n {
            Node::PendingReference(p) => Some(p.scope.clone()),
            _ => None,
        })
        .unwrap();
    assert!(pending.is_empty(), "{pending:?}");
}

#[tokio::test]
async fn scope_without_content_lasts() {
    let (doc, _) = tl_page(
        ".. tl:module:: a\n\n.. tl:class:: Y\n\n.. tl:current-module:: b\n\n.. tl:class:: Z\n",
    )
    .await;
    let ids: Vec<String> = targets(&doc).into_iter().map(|(id, _)| id).collect();
    assert_eq!(ids, ["tl.a", "tl.a.Y", "tl.b.Z"]);
}

#[tokio::test]
async fn page_scope_sets_no_scope() {
    let (doc, _) = tl_page(".. tl:header:: foo.h\n\n   .. tl:class:: X\n").await;
    assert_eq!(
        targets(&doc),
        [
            ("tl.foo.h".to_owned(), "header".to_owned()),
            ("tl.X".to_owned(), "class".to_owned())
        ]
    );
}

/// The auto directive of a header takes its name whole, and shows its doc
/// comment; what it declares keeps names without it.
#[tokio::test]
async fn auto_directive_of_a_header() {
    let items = json!([
        {
            "kind": "module", "construct": "header", "domain": "c", "path": ["geo/vec.h"],
            "signature": {"text": "#include \"geo/vec.h\""},
            "docs": "All about vectors.",
            "members": [
                {"kind": "function", "path": ["add"], "docs": "Adds."},
                {"kind": "namespace", "path": ["geo"]},
            ],
        },
        // Not a member of what is named like it.
        {
            "kind": "module", "construct": "header", "domain": "c", "path": ["rect.h"],
            "docs": "All about boxes.",
        },
        {"kind": "function", "domain": "c", "path": ["rect", "h"]},
        {"kind": "function", "domain": "c", "path": ["geo", "rect", "h"]},
    ]);
    let page = "```{c:auto-header} rect.h\n```\n\n```{c:auto-header} geo/vec.h\n```\n\nSee {c:func}`add`.\n";
    let out = build_family(&[("a.md", page)], json!({"items": items})).await;
    let (doc, diagnostics) = out
        .documents
        .iter()
        .find(|(d, _)| d.source == "a.md")
        .unwrap();
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let text = plain_text(&doc.children);
    assert!(
        text.contains("All about vectors.") && text.contains("Adds."),
        "{text}"
    );
    assert_eq!(
        targets(doc),
        [
            ("c.rect.h-header".to_owned(), "header".to_owned()),
            ("c.geo/vec.h".to_owned(), "header".to_owned()),
            ("c.add".to_owned(), "function".to_owned()),
        ]
    );
    assert_eq!(links(&doc.children), ["add() -> #c.add"]);
}

#[tokio::test]
async fn auto_checks_construct_then_kind() {
    let items = json!([{
        "kind": "module",
        "path": ["pkg"],
        "members": [{
            "kind": "class",
            "path": ["pkg", "C"],
            "members": [
                {"kind": "method", "path": ["pkg", "C", "made"], "construct": "class-method"},
                {"kind": "method", "path": ["pkg", "C", "plain"]}
            ]
        }]
    }]);
    let rst = ".. tl:auto-class-method:: pkg.C.made\n\n\
               .. tl:auto-class-method:: pkg.C.plain\n\n\
               .. tl:auto-class-method:: pkg.C\n";
    let out = build_with(Tl, &[("a.rst", rst)], json!({"items": items})).await;
    let (doc, diagnostics) = out
        .documents
        .iter()
        .find(|(d, _)| d.source == "a.rst")
        .unwrap();
    let ids: Vec<String> = targets(doc).into_iter().map(|(id, _)| id).collect();
    assert_eq!(ids, ["tl.pkg.C.made", "tl.pkg.C.plain"]);
    let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        messages,
        ["tl:auto-class-method: \"pkg.C\" is a class, not a class-method"]
    );
}

/// Names a vocabulary does not declare are left as they are: the host
/// warns of them (`unhandled-directive`).
#[tokio::test]
async fn undeclared_names_are_not_directives() {
    let (doc, _) = tl_page(".. tl:auto:: C\n\n.. tl:currentmodule:: a\n\n.. tl:class:: Y\n").await;
    let ids: Vec<String> = targets(&doc).into_iter().map(|(id, _)| id).collect();
    assert_eq!(ids, ["tl.Y"]);
    assert!(
        !doc.descendants()
            .any(|n| matches!(n, Node::Custom(c) if c.kind == "api-auto"))
    );
}

#[tokio::test]
async fn link_roles_entries() {
    let out = build_with(Tl, &[], json!({"items": []})).await;
    let entries: Vec<Value> = out
        .entries("link-roles")
        .into_iter()
        .map(|e| e.value)
        .collect();
    let takes = json!(["function", "classmethod"]);
    for (domain, role, domains) in [
        ("tl", "func", json!(["tl", "c"])),
        ("tl", "meth", json!(["tl", "c"])),
        ("tla", "func", json!(["tl", "tla", "c"])),
        ("tla", "meth", json!(["tl", "tla", "c"])),
    ] {
        let entry = json!({"domain": domain, "role": role, "kinds": takes, "domains": domains});
        assert!(entries.contains(&entry), "no {entry} in {entries:#?}");
    }
    assert_eq!(entries.len(), 4);
}

#[tokio::test]
async fn link_target_kind_is_object_type() {
    let items = json!([{
        "kind": "class",
        "path": ["C"],
        "members": [{"kind": "method", "path": ["C", "m"], "construct": "class-method"}]
    }]);
    let md = "```{tl:auto-class} C\n```\n";
    let out = build_with(Tl, &[("api.md", md)], json!({"items": items})).await;
    let kinds: Vec<(String, String)> = out
        .entries("link-targets")
        .into_iter()
        .map(|e| {
            (
                e.value["name"].as_str().unwrap().to_owned(),
                e.value["kind"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert!(
        kinds.contains(&("C.m".into(), "classmethod".into())),
        "{kinds:?}"
    );
}

/// The links `md`'s roles become, resolved by [`Tl`] against one index
/// holding its own items and the `c` items `c_items` (name, page), with
/// `c` as its fallback domain, as a family's index holds both.
fn tl_links(md: &str, own: &[(&str, &str)], c_items: &[(&str, &str)]) -> Vec<String> {
    let entry = |domain: &str, name: &str, page: &str| lsdocs_apidoc::index::Entry {
        domain: domain.into(),
        path: vec![name.into()],
        kind: ItemKind::Function,
        object_type: "function".into(),
        page: page.into(),
        anchor: lsdocs_apidoc::anchor(domain, &[name.into()]),
    };
    let mut index = lsdocs_apidoc::Index::new();
    for (name, page) in own {
        index.add(entry("tl", name, page));
    }
    for (name, page) in c_items {
        index.add(entry("c", name, page));
    }
    let (mut doc, _) =
        lsdocs_parser_markdown::myst::parse_with_syntax("a.md", md, &syntax(&Tl, false));
    let mut diagnostics = Vec::new();
    crate::domain::resolve_roles(
        &Tl,
        &crate::domain::Lookup::new(&index, &["c".to_owned()]),
        &mut doc.children,
        "a.md",
        &[],
        &mut diagnostics,
    );
    links(&doc.children)
}

#[test]
fn own_domain_wins_over_fallback() {
    assert_eq!(
        tl_links(
            "{tl:func}`add`\n",
            &[("add", "api/tl/add.md")],
            &[("add", "api/c/foo.md")]
        ),
        ["add() -> api/tl/add.md#tl.add"]
    );
}

#[test]
fn alias_prefix_roles_resolve() {
    assert_eq!(
        tl_links("{tla:func}`add`\n", &[("add", "api/tl/add.md")], &[]),
        ["add() -> api/tl/add.md#tl.add"]
    );
    // A miss stays a reference in the domain as written, so the site's
    // resolver uses that domain's roles (`js` searches `ts`, then `js`).
    let (mut doc, _) = lsdocs_parser_markdown::myst::parse_with_syntax(
        "a.md",
        "{tla:func}`nowhere`\n",
        &syntax(&Tl, false),
    );
    crate::domain::resolve_roles(
        &Tl,
        &crate::domain::Lookup::new(&lsdocs_apidoc::Index::new(), &[]),
        &mut doc.children,
        "a.md",
        &[],
        &mut Vec::new(),
    );
    assert_eq!(pending(&doc).domain, "tla");
}

#[tokio::test]
async fn nested_scope_constructs_are_qualified() {
    let (doc, _) = tl_page(
        ".. tl:module:: outer\n\n   .. tl:module:: inner\n\n      .. tl:class:: X\n\n\
         .. tl:current-module:: x\n\n.. tl:module:: b\n",
    )
    .await;
    let ids: Vec<String> = targets(&doc).into_iter().map(|(id, _)| id).collect();
    assert_eq!(
        ids,
        ["tl.outer", "tl.outer.inner", "tl.outer.inner.X", "tl.b"]
    );
}

#[tokio::test]
async fn generic_auto_takes_finer_constructs() {
    let mut items = items();
    items[0]["members"][0]["members"][0]["construct"] = json!("class-method");
    let out = build_run(
        &[("a.rst", ".. fk:auto-method:: pkg.Greeter.greet\n")],
        json!({"items": items}),
    )
    .await;
    let (doc, diagnostics) = out
        .documents
        .iter()
        .find(|(d, _)| d.source == "a.rst")
        .unwrap();
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    find(doc, "fk.pkg.Greeter.greet");
}

#[test]
fn vocabulary_problems() {
    assert_eq!(Tl.vocabulary().problems(), Vec::<String>::new());
    assert_eq!(Fake.vocabulary().problems(), Vec::<String>::new());
    let mut broken = Tl.vocabulary();
    broken
        .aliases
        .push(Alias::directive("autoclass", "auto-klass"));
    broken.aliases.push(Alias::role("fn", "fun"));
    broken
        .constructs
        .push(Construct::new("class", ItemKind::Class, "class"));
    assert_eq!(
        broken.problems(),
        [
            "the construct `class` is declared twice",
            "the directive alias `autoclass` stands for `auto-klass`, which is not declared",
            "the role alias `fn` stands for `fun`, which is not declared",
        ]
    );
}

/// A language of the test family: [`Tl`], or a minimal C.
#[derive(Clone, Copy, PartialEq)]
enum Tf {
    Tl,
    C,
}

impl Language for Tf {
    fn domain(&self) -> &str {
        match self {
            Tf::Tl => "tl",
            Tf::C => "c",
        }
    }
    fn name(&self) -> &str {
        match self {
            Tf::Tl => "Test",
            Tf::C => "C",
        }
    }
    fn code_language(&self) -> &str {
        "text"
    }
    fn extract(&self, options: &Value, root: &Path, run: &Run) -> Result<Extracted, String> {
        Fake.extract(options, root, run)
    }
    fn vocabulary(&self) -> Vocabulary {
        match self {
            Tf::Tl => Tl.vocabulary(),
            Tf::C => Vocabulary {
                constructs: vec![
                    Construct::new("function", ItemKind::Function, "function"),
                    Construct::new("header", ItemKind::Module, "header").scope(ScopeKind::Page),
                ],
                roles: vec![RoleDecl::new("func", &["function"])],
                ..Vocabulary::default()
            },
        }
    }
}

/// The test family: `tl` (falling back to `c`) and `c`, its items the
/// `items` option, each top-level item naming its domain.
struct TestFamily;

impl Family for TestFamily {
    type Language = Tf;
    fn name(&self) -> &str {
        "tf"
    }
    fn languages(&self) -> &[Tf] {
        &[Tf::Tl, Tf::C]
    }
    /// A `tl` item with C linkage is also a `c` target, by its own name.
    fn also_in(&self, item: &Item) -> Vec<(String, Vec<String>)> {
        match item.extra.get("linkage").map(String::as_str) {
            Some("C") => vec![("c".into(), vec![item.name().to_owned()])],
            _ => Vec::new(),
        }
    }
    fn extract(&self, options: &Value, root: &Path, run: &Run) -> Result<Extracted, String> {
        Fake.extract(options, root, run)
    }
}

/// A `c` header `lib` with a function `add`, and a `tl` module `app`
/// whose docs refer to it.
fn family_items() -> Value {
    json!([
        {"kind": "module", "path": ["lib"], "domain": "c", "members": [
            {"kind": "function", "path": ["lib", "add"]}
        ]},
        {"kind": "module", "path": ["app"], "domain": "tl",
         "docs": "Uses {tl:func}`lib.add`.\n"}
    ])
}

async fn build_family(pages: &[(&str, &str)], options: Value) -> TestRun {
    let primary = options["primary"].as_str().map(str::to_owned);
    let syntax = family_syntax(&TestFamily, primary.as_deref());
    build_plugin(family(TestFamily, "0.0.0"), &syntax, pages, options).await
}

#[test]
fn family_declares_every_language() {
    let plugin = family(TestFamily, "0.0.0");
    let setup = lsdocs_plugin_sdk::Setup::with_settings(InitializeParams::default(), json!({}));
    let caps = serde_json::to_value(plugin.capabilities_for(&setup)).unwrap();
    let text = caps.to_string();
    assert!(text.contains("apidoc-tf-index"), "{caps:#}");
    assert!(!text.contains("apidoc-c-index"), "{caps:#}");
    let syntax = family_syntax(&TestFamily, None);
    let directives: Vec<&str> = syntax.directives.iter().map(|d| d.name.as_str()).collect();
    for name in [
        "c:function",
        "c:auto-function",
        "c:header",
        "c:auto-header",
        "tl:class",
        "tla:class",
    ] {
        assert!(directives.contains(&name), "{name}: {directives:?}");
    }
    let roles: Vec<&str> = syntax.roles.iter().map(|r| r.name.as_str()).collect();
    assert!(
        roles.contains(&"c:func") && roles.contains(&"tl:func"),
        "{roles:?}"
    );
}

#[tokio::test]
async fn role_falls_back_within_family() {
    let out = build_family(
        &[
            ("a.md", "{tl:func}`lib.add`\n"),
            ("api.md", "```{c:auto-function} lib.add\n```\n"),
        ],
        json!({"items": family_items()}),
    )
    .await;
    let (a, _) = out
        .documents
        .iter()
        .find(|(d, _)| d.source == "a.md")
        .unwrap();
    assert_eq!(links(&a.children), ["lib.add() -> api.md#c.lib.add"]);
}

#[tokio::test]
async fn placed_docs_fall_back_within_family() {
    let md = "```{tl:auto-module} app\n```\n\n```{c:auto-function} lib.add\n```\n";
    let out = build_family(&[("api.md", md)], json!({"items": family_items()})).await;
    let (api, _) = &out.documents[0];
    assert_eq!(links(&api.children), ["lib.add() -> #c.lib.add"]);
}

#[test]
fn fallback_outside_family_is_a_problem() {
    let problems = family_problems(&Single::new(Tl));
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("`c`"), "{problems:?}");
    assert!(family_problems(&TestFamily).is_empty());
}

#[tokio::test]
async fn primary_names_a_domain() {
    let syntax = family_syntax(&TestFamily, Some("c"));
    let bare: Vec<&str> = syntax
        .roles
        .iter()
        .map(|r| r.name.as_str())
        .filter(|n| !n.contains(':'))
        .collect();
    assert_eq!(bare, ["func"]);
    let out = build_family(
        &[
            ("a.md", "{func}`lib.add`\n"),
            ("api.md", "```{c:auto-function} lib.add\n```\n"),
        ],
        json!({"items": family_items(), "primary": "c"}),
    )
    .await;
    let (a, _) = out
        .documents
        .iter()
        .find(|(d, _)| d.source == "a.md")
        .unwrap();
    assert_eq!(links(&a.children), ["lib.add() -> api.md#c.lib.add"]);
    let err = crate::family::primary(&TestFamily, &json!({"primary": true})).unwrap_err();
    assert!(err.contains("`tl`") && err.contains("`c`"), "{err}");
    assert_eq!(
        crate::family::primary(&Single::new(Tl), &json!({"primary": true})).unwrap(),
        Some("tl".to_owned())
    );
}

/// [`family_items`], with a `tl` function `app.run` that is also a `c`
/// target (C linkage), and C's `add` documented as calling it.
fn linked_items() -> Value {
    json!([
        {"kind": "module", "path": ["lib"], "domain": "c", "members": [
            {"kind": "function", "path": ["lib", "add"],
             "docs": "Calls {tl:func}`app.run`.\n"}
        ]},
        {"kind": "module", "path": ["app"], "domain": "tl", "members": [
            {"kind": "function", "path": ["app", "run"], "extra": {"linkage": "C"}}
        ]}
    ])
}

/// The last domain's auto-placed item names the first domain's role: it
/// resolves, whatever order the family declares its languages in.
#[tokio::test]
async fn auto_docs_resolve_every_domains_roles() {
    let out = build_family(
        &[
            ("a.md", "```{c:auto-function} lib.add\n```\n"),
            ("api.md", "```{tl:auto-module} app\n```\n"),
        ],
        json!({"items": linked_items()}),
    )
    .await;
    let (a, _) = out
        .documents
        .iter()
        .find(|(d, _)| d.source == "a.md")
        .unwrap();
    let found = links(&a.children);
    assert!(
        found.iter().any(|l| l.ends_with("api.md#tl.app.run")),
        "{found:?}"
    );
}

/// A scope written for one domain does not qualify another's roles: a
/// `c` role inside a `tl` module named `app` is not looked up as
/// `app.run`, so with `c` items `app.run` and `lib.run` it is ambiguous.
#[tokio::test]
async fn scopes_are_their_domains() {
    let out = build_family(
        &[
            (
                "a.md",
                "```{tl:module} app

{c:func}`run`
```
",
            ),
            (
                "api.md",
                "```{c:auto-function} app.run\n```\n\n```{c:auto-function} lib.run\n```\n",
            ),
        ],
        json!({"items": json!([
            {"kind": "module", "path": ["app"], "domain": "c", "members": [
                {"kind": "function", "path": ["app", "run"]}
            ]},
            {"kind": "module", "path": ["lib"], "domain": "c", "members": [
                {"kind": "function", "path": ["lib", "run"]}
            ]}
        ])}),
    )
    .await;
    let (_, diagnostics) = out
        .documents
        .iter()
        .find(|(d, _)| d.source == "a.md")
        .unwrap();
    assert!(
        diagnostics
            .iter()
            .any(|d| d.message.contains("more than one target")),
        "{diagnostics:?}"
    );
}

/// An item described in one domain scopes only that domain's roles: a
/// `tl` role in a `c:function add` description is not looked up as
/// `add.run`, so with `tl` items `add.run` and `other.run` it is ambiguous.
#[tokio::test]
async fn item_scopes_are_their_domains() {
    let out = build_family(
        &[
            (
                "a.md",
                "```{c:function} add()

{tl:func}`run`
```
",
            ),
            (
                "api.md",
                "```{tl:auto-module} add\n```\n\n```{tl:auto-module} other\n```\n",
            ),
        ],
        json!({"items": json!([
            {"kind": "module", "path": ["add"], "domain": "tl", "members": [
                {"kind": "function", "path": ["add", "run"]}
            ]},
            {"kind": "module", "path": ["other"], "domain": "tl", "members": [
                {"kind": "function", "path": ["other", "run"]}
            ]}
        ])}),
    )
    .await;
    let (_, diagnostics) = out
        .documents
        .iter()
        .find(|(d, _)| d.source == "a.md")
        .unwrap();
    assert!(
        diagnostics
            .iter()
            .any(|d| d.message.contains("more than one target")),
        "{diagnostics:?}"
    );
}

/// A family indexes an item under the extra domains it names (C linkage).
#[tokio::test]
async fn extra_domains_index_an_item() {
    let out = build_family(
        &[
            ("a.md", "{c:func}`run`\n"),
            ("api.md", "```{tl:auto-module} app\n```\n"),
        ],
        json!({"items": linked_items()}),
    )
    .await;
    let (a, _) = out
        .documents
        .iter()
        .find(|(d, _)| d.source == "a.md")
        .unwrap();
    assert_eq!(links(&a.children), ["run() -> api.md#tl.app.run"]);
    let targets: Vec<(String, String)> = out
        .entries("link-targets")
        .into_iter()
        .map(|e| {
            (
                e.value["domain"].as_str().unwrap().to_owned(),
                e.value["name"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert!(targets.contains(&("c".into(), "run".into())), "{targets:?}");
}

/// Without `primary`, unprefixed roles are not the domain's, even where
/// another plugin declares them.
#[tokio::test]
async fn bare_roles_need_primary() {
    let syntax = syntax(&Fake, true);
    let out = build_plugin(
        plugin(Fake, "0.0.0"),
        &syntax,
        &[("a.md", "{func}`pkg.helper`\n")],
        json!({"items": items()}),
    )
    .await;
    let (a, _) = out
        .documents
        .iter()
        .find(|(d, _)| d.source == "a.md")
        .unwrap();
    assert!(links(&a.children).is_empty());
}

/// Items of a domain the family lacks are reported, not dropped silently.
#[tokio::test]
async fn unknown_item_domains_warn() {
    let out = build_family(
        &[],
        json!({"items": json!([{"kind": "module", "path": ["x"], "domain": "c++"}])}),
    )
    .await;
    let messages: Vec<String> = out
        .project_diagnostics
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert!(
        messages
            .iter()
            .any(|m| m.contains("`c++`") && m.contains("`tl`")),
        "{messages:?}"
    );
}

/// A family's `primary` and domain tables are checked when the settings
/// are read: one error, naming what is allowed.
#[test]
fn family_settings_are_checked_at_setup() {
    let dir = std::env::temp_dir().join(format!("lsdocs-apidoc-tf-{}", std::process::id()));
    let settings = dir.join("lsdocs/tf/settings.toml");
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    let params = InitializeParams {
        config: lsdocs_plugin_sdk::protocol::ConfigInfo {
            dir: dir.to_string_lossy().into_owned(),
            name: "tf".into(),
        },
        ..InitializeParams::default()
    };
    let setup = |text: &str| {
        std::fs::write(&settings, text).unwrap();
        family(TestFamily, "0.0.0").setup(&params)
    };
    let primary_true = setup("primary = true\n");
    let primary_unknown = setup("primary = \"cxx\"\n");
    let bad_key = setup("ouput = \"x\"\n");
    let fine = setup("primary = \"c\"\n");
    let _ = std::fs::remove_dir_all(&dir);
    let err = primary_true.unwrap_err();
    assert!(err.contains("`tl`") && err.contains("`c`"), "{err}");
    assert!(primary_unknown.unwrap_err().contains("`cxx`"));
    assert!(bad_key.unwrap_err().contains("`ouput`"));
    assert!(fine.is_ok(), "{fine:?}");
}

/// A language whose `func` role takes functions and classes, as
/// TypeScript's (and Sphinx's `js:func`) does.
#[derive(Clone, Copy)]
struct Ts;

impl Language for Ts {
    fn domain(&self) -> &str {
        "ts"
    }
    fn name(&self) -> &str {
        "TypeScript"
    }
    fn code_language(&self) -> &str {
        "text"
    }
    fn extract(&self, options: &Value, root: &Path, run: &Run) -> Result<Extracted, String> {
        Fake.extract(options, root, run)
    }
    fn vocabulary(&self) -> Vocabulary {
        Vocabulary {
            constructs: vec![
                Construct::new("module", ItemKind::Module, "module").scope(ScopeKind::Names),
                Construct::new("function", ItemKind::Function, "function"),
                Construct::new("class", ItemKind::Class, "class"),
                Construct::new("macro", ItemKind::Macro, "macro"),
            ],
            roles: vec![
                RoleDecl::new("func", &["function", "class"]),
                RoleDecl::new("obj", &[]),
                RoleDecl::new("macro", &["macro"]),
            ],
            ..Vocabulary::default()
        }
    }
}

/// A role taking callables and classes shows `()` after a function and
/// nothing after a class: the target's kind decides, in pages and placed
/// doc comments alike.
#[tokio::test]
async fn parentheses_follow_the_targets_kind() {
    let md = "{ts:func}`m.f` and {ts:func}`m.C`\n";
    let items = json!([{
        "kind": "module",
        "path": ["m"],
        "docs": md,
        "members": [
            {"kind": "function", "path": ["m", "f"]},
            {"kind": "class", "path": ["m", "C"]}
        ]
    }]);
    let api = "```{ts:auto-module} m\n```\n";
    let out = build_with(
        Ts,
        &[("a.md", md), ("api.md", api)],
        json!({"items": items}),
    )
    .await;
    let page = |source: &str| {
        let (doc, _) = out
            .documents
            .iter()
            .find(|(d, _)| d.source == source)
            .unwrap();
        links(&doc.children)
    };
    assert_eq!(
        page("a.md"),
        ["m.f() -> api.md#ts.m.f", "m.C -> api.md#ts.m.C"]
    );
    // In a placed doc comment too.
    assert_eq!(page("api.md"), ["m.f() -> #ts.m.f", "m.C -> #ts.m.C"]);
}

/// In a family of several, a domain without items gets no pages; its
/// index page is left out too.
/// A role that names no callable shows no `()`, even after a function:
/// `obj` takes any kind, as Sphinx's `:obj:` does.
#[tokio::test]
async fn any_kind_roles_show_no_parentheses() {
    let md = "{ts:obj}`m.f`\n";
    let items = json!([{
        "kind": "module",
        "path": ["m"],
        "docs": md,
        "members": [{"kind": "function", "path": ["m", "f"]}]
    }]);
    let api = "```{ts:auto-module} m\n```\n";
    let out = build_with(
        Ts,
        &[("a.md", md), ("api.md", api)],
        json!({"items": items}),
    )
    .await;
    let shown: Vec<String> = out
        .documents
        .iter()
        .flat_map(|(d, _)| links(&d.children))
        .collect();
    assert_eq!(shown.len(), 2, "{shown:?}");
    for (doc, _) in &out.documents {
        let shown = links(&doc.children);
        assert!(
            shown.iter().all(|l| !l.contains("()")),
            "{}: {shown:?}",
            doc.source
        );
    }
}

/// Macros show no `()`, resolved or not, as Sphinx's `c:macro` does not:
/// an object-like macro takes no arguments, and a function-like one is
/// named without them.
#[tokio::test]
async fn macros_show_no_parentheses() {
    let md = "{ts:macro}`m.MAX` and {ts:macro}`m.NONE`\n";
    let items = json!([{
        "kind": "module",
        "path": ["m"],
        "members": [{"kind": "macro", "path": ["m", "MAX"]}]
    }]);
    let api = "```{ts:auto-module} m\n```\n";
    let out = build_with(
        Ts,
        &[("a.md", md), ("api.md", api)],
        json!({"items": items}),
    )
    .await;
    let (doc, _) = out
        .documents
        .iter()
        .find(|(d, _)| d.source == "a.md")
        .unwrap();
    assert_eq!(links(&doc.children), ["m.MAX -> api.md#ts.m.MAX"]);
    let text = plain_text(&doc.children);
    assert!(!text.contains("()"), "{text}");
}

/// A name part holding a separator (a header, `point.h`) is linked by
/// its whole name, and `~` shows the whole part.
#[tokio::test]
async fn dotted_name_parts_link() {
    let md = "{ts:obj}`m.point.h` and {ts:obj}`~m.point.h`\n";
    let items = json!([{
        "kind": "module",
        "path": ["m"],
        "members": [{"kind": "class", "path": ["m", "point.h"]}]
    }]);
    let api = "```{ts:auto-module} m\n```\n";
    let out = build_with(
        Ts,
        &[("a.md", md), ("api.md", api)],
        json!({"items": items}),
    )
    .await;
    let (doc, _) = out
        .documents
        .iter()
        .find(|(d, _)| d.source == "a.md")
        .unwrap();
    assert_eq!(
        links(&doc.children),
        [
            "m.point.h -> api.md#ts.m.point.h",
            "point.h -> api.md#ts.m.point.h"
        ]
    );
}

#[test]
fn stripping_leaves_other_plugins_scope_markers() {
    let marker = |domain: &str| {
        Node::Custom(lsdocs_plugin_sdk::doctree::Custom {
            kind: "api-scope".into(),
            attrs: [("domain".to_owned(), json!(domain))].into(),
            ..Default::default()
        })
    };
    let mut nodes = vec![marker("fk"), marker("rs")];
    crate::domain::strip_scope_markers(&mut nodes, &["fk"]);
    assert_eq!(nodes, [marker("rs")]);
}

#[tokio::test]
async fn no_scope_marker_is_left() {
    // A page whose only directive sets the scope has no role to resolve.
    let out = build(
        &[("guide.md", "```{fk:current-module} pkg\n```\n")],
        json!({"items": []}),
    )
    .await;
    assert!(
        !out[0]
            .0
            .descendants()
            .any(|n| matches!(n, Node::Custom(c) if c.kind == "api-scope")),
        "{:?}",
        out[0].0
    );
}
