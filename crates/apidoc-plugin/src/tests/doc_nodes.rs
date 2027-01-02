//! A language's own comment constructs, as nodes at their tokens.

#![allow(clippy::unwrap_used, clippy::panic)]

use lsdocs_apidoc::placeholder;
use lsdocs_plugin_sdk::doctree::{Node, plain_text};
use serde_json::{Value, json};

use super::{Extracted, Fake, Language, Path, Run, Vocabulary};
use super::{block, body, build, build_run, build_with, links, lint};

/// The module `pkg` with `helper` and `f`, whose doc comment is `docs`
/// with `nodes` at its tokens.
fn items_with(docs: &str, nodes: Value) -> Value {
    json!([{
        "kind": "module",
        "path": ["pkg"],
        "members": [
            {"kind": "function", "path": ["pkg", "helper"]},
            {"kind": "function", "path": ["pkg", "f"], "docs": docs, "docs_nodes": nodes},
        ]
    }])
}

const PLACE: &str = "```{fk:auto-function} pkg.f\n```\n\n```{fk:auto-function} pkg.helper\n```\n";

fn code_block(original: &str) -> Value {
    json!([{
        "node": {"kind": "code-block", "language": "c", "code": "int x;"},
        "original": original,
    }])
}

#[tokio::test]
async fn role_token_resolves_like_a_written_role() {
    let docs = format!("Calls {}.", placeholder(0));
    let nodes = json!([{
        "node": {"kind": "role", "domain": "fk", "role": "func", "target": "helper"},
        "original": "{@link helper}",
    }]);
    let out = build(
        &[("guide.md", PLACE)],
        json!({"items": items_with(&docs, nodes)}),
    )
    .await;
    let (guide, diagnostics) = &out[0];
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let f = block(guide, "fk.pkg.f");
    // Resolved from the item's scope, with `()` as a written role has.
    assert_eq!(links(f.children()), ["helper() -> #fk.pkg.helper"]);
}

#[tokio::test]
async fn code_block_token_replaces_its_paragraph() {
    let docs = format!("Before.\n\n{}\n\nAfter.", placeholder(0));
    let out = build(
        &[("guide.md", PLACE)],
        json!({"items": items_with(&docs, code_block("\\code int x; \\endcode"))}),
    )
    .await;
    let (guide, diagnostics) = &out[0];
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let f = block(guide, "fk.pkg.f");
    let codes: Vec<(Option<&str>, &str)> = f
        .descendants()
        .filter_map(|n| match n {
            Node::CodeBlock(c) if c.value == "int x;" => {
                Some((c.language.as_deref(), c.value.as_str()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(codes, [(Some("c"), "int x;")]);
    let paragraphs: Vec<String> = f
        .descendants()
        .filter_map(|n| match n {
            Node::Paragraph(p) => Some(plain_text(&p.children)),
            _ => None,
        })
        .collect();
    assert_eq!(paragraphs, ["Before.", "After."]);
}

#[tokio::test]
async fn block_node_inside_a_sentence_keeps_its_text() {
    let docs = format!("See {} here.", placeholder(0));
    let out = build(
        &[("guide.md", PLACE)],
        json!({"items": items_with(&docs, code_block("\\code x\\endcode"))}),
    )
    .await;
    let (guide, diagnostics) = &out[0];
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert!(
        diagnostics[0].message.contains("\\code x\\endcode"),
        "{diagnostics:?}"
    );
    let text = plain_text(block(guide, "fk.pkg.f").children());
    assert!(text.contains("See \\code x\\endcode here."), "{text}");
}

#[tokio::test]
async fn token_with_unknown_index_stays_text() {
    let docs = format!("Odd {} and \u{E000}x.", placeholder(5));
    let out = build(
        &[("guide.md", PLACE)],
        json!({"items": items_with(&docs, json!([]))}),
    )
    .await;
    let (guide, diagnostics) = &out[0];
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let text = plain_text(block(guide, "fk.pkg.f").children());
    assert!(
        text.contains(&format!("Odd {} and \u{E000}x.", placeholder(5))),
        "{text}"
    );
}

#[tokio::test]
async fn diagnostic_after_a_token_points_into_the_source() {
    // Written `See {@link helper} and see:fk:func:`helper`.` at byte 100.
    let token = placeholder(0);
    let docs = format!("See {token} and see:fk:func:`helper`.");
    let t = u32::try_from(token.len()).unwrap();
    let after = u32::try_from(docs.len()).unwrap() - (4 + t);
    let map = json!([
        {"text": [0, 4], "source": [100, 104]},
        {"text": [4, 4 + t], "source": [104, 118]},
        {"text": [4 + t, 4 + t + after], "source": [118, 118 + after]},
    ]);
    let nodes = json!([{
        "node": {"kind": "role", "domain": "fk", "role": "func", "target": "helper"},
        "original": "{@link helper}",
    }]);
    let mut items = items_with(&docs, nodes);
    items[0]["members"][1]["docs_map"] = map;
    items[0]["members"][1]["location"] = json!({"file": "src/pkg.fk", "line": 1});
    let out = build_run(
        &[("guide.md", PLACE)],
        json!({"items": items, "doc_format": "rst"}),
    )
    .await;
    let found = lint(&out);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "role-glued-to-text");
    // `:` after `see`, 8 bytes into ` and see:...`, which starts at 118.
    assert_eq!(found[0].2, 118 + 8);
}

#[tokio::test]
async fn language_adjusts_parsed_code_blocks() {
    let docs = format!(
        "```sample\na\n```\n\n- One:\n\n  ```sample\n  b\n  ```\n\n```sh\nc\n```\n\n{}",
        placeholder(0)
    );
    let recorded = json!([{
        "node": {"kind": "code-block", "language": "sample", "code": "d"},
        "original": "d",
    }]);
    let out = build(
        &[("guide.md", PLACE)],
        json!({"items": items_with(&docs, recorded)}),
    )
    .await;
    let f = block(&out[0].0, "fk.pkg.f");
    let languages: Vec<&str> = f
        .descendants()
        .filter_map(|n| match n {
            Node::CodeBlock(c) => c.language.as_deref(),
            _ => None,
        })
        .collect();
    // The signature's, the parsed ones', and the recorded one's.
    assert_eq!(languages, ["text", "fake", "fake", "sh", "sample"]);
}

/// [`Fake`], as a language that does not say what its code blocks are.
#[derive(Clone, Copy)]
struct Plain;

impl Language for Plain {
    fn domain(&self) -> &str {
        Fake.domain()
    }
    fn name(&self) -> &str {
        Fake.name()
    }
    fn code_language(&self) -> &str {
        "plain"
    }
    fn vocabulary(&self) -> Vocabulary {
        Fake.vocabulary()
    }
    fn extract(&self, options: &Value, root: &Path, run: &Run) -> Result<Extracted, String> {
        Fake.extract(options, root, run)
    }
}

/// A block that names no language is the API's, however it is written.
#[tokio::test]
async fn code_blocks_are_the_languages_by_default() {
    let markdown = format!(
        "```\na\n```\n\n```sh\nb\n```\n\n- One:\n\n  ```text\n  c\n  ```\n\n\
         ```{{code-block}}\nd\n```\n\n{}\n\n    f\n",
        placeholder(0)
    );
    let rst = "One::\n\n  a\n\n.. code-block:: sh\n\n   b\n\n.. code::\n\n   c\n\n>>> d\n";
    let recorded = json!([{"node": {"kind": "code-block", "code": "e"}, "original": "e"}]);
    for (format, docs, recorded, expected) in [
        (
            "md",
            markdown.as_str(),
            recorded,
            ["plain a", "sh b", "text c", "plain d", "plain e", "plain f"].as_slice(),
        ),
        (
            "rst",
            rst,
            json!([]),
            &["plain a", "sh b", "plain c", "pycon >>> d"],
        ),
    ] {
        let options = json!({"items": items_with(docs, recorded), "doc_format": format});
        let run = build_with(Plain, &[("guide.md", PLACE)], options).await;
        let f = block(&run.documents[0].0, "fk.pkg.f");
        let blocks: Vec<String> = f
            .descendants()
            .filter_map(|n| match n {
                Node::CodeBlock(c) => Some((&c.language, &c.value)),
                Node::Directive(d) => Some((&d.argument, d.content.as_ref()?)),
                _ => None,
            })
            .map(|(language, code)| {
                let language = language.as_deref().unwrap_or("-");
                format!("{language} {}", code.trim_end())
            })
            .collect();
        // The signature goes first.
        assert_eq!(blocks[1..], *expected, "{format}");
    }
}

#[tokio::test]
async fn language_adjusts_code_directives() {
    let docs = "```{code-block} sample\n:linenos:\n\na\n```\n\n- ```{sourcecode} sample\n  b\n  ```\n\n```{code-block} sh\nc\n```\n\n```{code-block}\nd\n```\n\n```{aside} sample\ne\n```\n";
    let out = build(
        &[("guide.md", PLACE)],
        json!({"items": items_with(docs, json!([]))}),
    )
    .await;
    let f = block(&out[0].0, "fk.pkg.f");
    let directives: Vec<(Option<&str>, &str, usize)> = f
        .descendants()
        .filter_map(|n| match n {
            Node::Directive(d) => Some((
                d.argument.as_deref(),
                d.content.as_deref().unwrap_or_default().trim_end(),
                d.options.len(),
            )),
            _ => None,
        })
        .collect();
    assert_eq!(
        directives,
        [
            (Some("fake"), "a", 1),
            (Some("fake"), "b", 0),
            (Some("sh"), "c", 0),
            (None, "d", 0),
            (Some("sample"), "e", 0),
        ]
    );
}

#[tokio::test]
async fn tokens_in_verbatim_text_are_restored() {
    let token = placeholder(0);
    let docs = format!(
        "`{token}`\n\n```sh\n{token}\n```\n\n```{{nope}} {token}\n:option: {token}\n\n{token}\n```\n\n\
         ```{{admonition}} See {token}\nText.\n```\n"
    );
    let nodes = json!([{
        "node": {"kind": "role", "domain": "fk", "role": "func", "target": "helper"},
        "original": "[`helper`]",
    }]);
    let out = build(
        &[("guide.md", PLACE)],
        json!({"items": items_with(&docs, nodes)}),
    )
    .await;
    let shown = serde_json::to_string(block(&out[0].0, "fk.pkg.f")).unwrap();
    assert!(!shown.contains('\u{E000}'), "{shown}");
    // The span, the fence, and the directive's argument, option and content.
    assert_eq!(shown.matches("[`helper`]").count(), 5, "{shown}");
    // An admonition's title is text: what the reference shows.
    let title = out[0].0.descendants().find_map(|n| match n {
        Node::Admonition(a) => a.title.as_deref(),
        _ => None,
    });
    assert_eq!(title, Some("See helper"));
}

/// What the extractor says of an item is shown outside the headings of
/// its doc comment, which it may lack.
#[tokio::test]
async fn deprecation_and_sections_from_the_source() {
    let items = json!([{
        "kind": "module", "path": ["pkg"],
        "docs": "The package.\n\n# Examples\n\nNone.\n",
        "deprecated": "Since 1.2: use *that*.",
        "sections": [["Implements", format!("- {}", lsdocs_apidoc::placeholder(0))]],
        "docs_nodes": [{
            "node": {"kind": "role", "domain": "fk", "role": "obj", "target": "pkg.f"},
            "original": "f",
        }],
        "members": [{"kind": "function", "path": ["pkg", "f"], "deprecated": ""}],
    }]);
    let page = "```{fk:auto-module} pkg\n```\n";
    let out = build_run(&[("a.md", page)], json!({"items": items})).await;
    let (doc, diagnostics) = &out.documents[0];
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let children = body(block(doc, "fk.pkg"));
    let at = |what: &str, found: &dyn Fn(&Node) -> bool| {
        children
            .iter()
            .position(found)
            .unwrap_or_else(|| panic!("no {what} in {children:#?}"))
    };
    let deprecated = at("admonition", &|n| {
        matches!(n, Node::Admonition(a) if a.kind == "deprecated"
            && plain_text(&a.children) == "Since 1.2: use that.")
    });
    let heading = at("section", &|n| matches!(n, Node::Section(_)));
    let title = at("title", &|n| {
        matches!(n, Node::Custom(c) if c.kind == "api-field"
            && plain_text(c.children[0].children()) == "Implements")
    });
    assert!(deprecated < heading && heading < title);
    assert_eq!(links(&children[title..]), ["pkg.f -> #fk.pkg.f"]);
    assert!(
        body(block(doc, "fk.pkg.f"))
            .iter()
            .any(|n| matches!(n, Node::Admonition(a) if a.kind == "deprecated"))
    );
}

/// `f`'s doc comment `docs` with mentions of `targets` at its tokens, each
/// written `<target>`: the links in it, and its text.
async fn mentions(docs: &str, targets: &[&str]) -> (Vec<String>, String) {
    let nodes: Vec<Value> = targets
        .iter()
        .map(|target| {
            json!({
                "node": {"kind": "mention", "domain": "fk", "target": target},
                "original": format!("<{target}>"),
            })
        })
        .collect();
    let mut items = items_with(docs, json!(nodes));
    let members = items[0]["members"].as_array_mut().unwrap();
    members.push(json!({"kind": "class", "path": ["pkg", "Box"], "members": [
        {"kind": "method", "path": ["pkg", "Box", "open"]},
    ]}));
    // Documented nowhere.
    members.push(json!({"kind": "function", "path": ["pkg", "unplaced"]}));
    let place = format!("{PLACE}\n```{{fk:auto-class}} pkg.Box\n```\n");
    let out = build(&[("guide.md", &place)], json!({"items": items})).await;
    let (guide, diagnostics) = &out[0];
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert!(
        !guide
            .descendants()
            .any(|n| matches!(n, Node::Custom(c) if c.kind == "api-mention"))
    );
    let f = block(guide, "fk.pkg.f");
    let text = f.descendants().find_map(|n| match n {
        Node::Paragraph(p) => Some(plain_text(&p.children)),
        _ => None,
    });
    (links(f.children()), text.unwrap())
}

/// What may be a reference is one if it names an item from where it is,
/// and otherwise the text as written, with no warning.
#[tokio::test]
async fn mentions_link_what_they_name() {
    let (found, text) = mentions(
        &format!("See {}, {}.", placeholder(0), placeholder(1)),
        &["helper()", "Box.open"],
    )
    .await;
    assert_eq!(
        found,
        ["helper() -> #fk.pkg.helper", "Box.open -> #fk.pkg.Box.open"]
    );
    assert_eq!(text, "See helper(), Box.open.");
    let (found, text) = mentions(
        &format!(
            "See {}, {}, {}, {}.",
            placeholder(0),
            placeholder(1),
            placeholder(2),
            placeholder(3)
        ),
        // Unknown; not in scope; no function; not on a page.
        &["nothing()", "open()", "Box()", "unplaced()"],
    )
    .await;
    assert_eq!(found, [""; 0]);
    assert_eq!(text, "See <nothing()>, <open()>, <Box()>, <unplaced()>.");
}

/// One written elsewhere is seen from there.
#[tokio::test]
async fn mentions_are_seen_from_their_scope() {
    let docs = format!("See {}.", placeholder(0));
    let nodes = json!([{
        "node": {"kind": "mention", "domain": "fk", "target": "open()", "scope": ["pkg", "Box"]},
        "original": "open()",
    }]);
    let mut items = items_with(&docs, nodes);
    let members = items[0]["members"].as_array_mut().unwrap();
    members.push(json!({"kind": "class", "path": ["pkg", "Box"], "members": [
        {"kind": "method", "path": ["pkg", "Box", "open"]},
    ]}));
    let place = format!("{PLACE}\n```{{fk:auto-class}} pkg.Box\n```\n");
    let out = build(&[("guide.md", &place)], json!({"items": items})).await;
    let f = block(&out[0].0, "fk.pkg.f");
    assert_eq!(links(f.children()), ["open() -> #fk.pkg.Box.open"]);
}

/// Text no parser reads has what the doc comment had there.
#[tokio::test]
async fn tokens_in_attributes_are_restored() {
    let docs = format!(
        "![the {} x](a.png), [t](https://x.org \"see {} x\") and [u][r].\n\n[r]: {}",
        placeholder(0),
        placeholder(1),
        placeholder(2)
    );
    let node = json!({
        "node": {"kind": "mention", "domain": "fk", "target": "helper()"},
        "original": "helper()",
    });
    let out = build(
        &[("guide.md", PLACE)],
        json!({"items": items_with(&docs, json!([node, node, {"node": node["node"], "original": "#helper"}]))}),
    )
    .await;
    let f = block(&out[0].0, "fk.pkg.f");
    let found: Vec<String> = f
        .descendants()
        .filter_map(|n| match n {
            Node::Image(i) => Some(i.alt.clone()),
            Node::Link(l) => Some(l.title.clone().unwrap_or_else(|| l.url.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(found, ["the helper() x", "see helper() x", "#helper"]);
}

/// The title of a label is its heading's as shown, by which copies are told.
#[tokio::test]
async fn labels_have_titles_without_tokens() {
    let node = |target: &str| {
        json!({
            "node": {"kind": "mention", "domain": "fk", "target": target},
            "original": target,
        })
    };
    let title = |i: usize| format!("(how)=\n## Using {}\n", placeholder(i));
    let docs = format!("See {}.\n\n{}", placeholder(0), title(1));
    let mut items = items_with(&docs, json!([node("f()"), node("helper()")]));
    items[0]["members"][0]["docs"] = json!(title(0));
    items[0]["members"][0]["docs_nodes"] = json!([node("helper()")]);
    let out = build(&[("guide.md", PLACE)], json!({"items": items})).await;
    let (guide, diagnostics) = &out[0];
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let labels: Vec<_> = guide
        .descendants()
        .filter_map(|n| match n {
            Node::ObjectTarget(t) if t.domain == "std" => t.display.as_deref(),
            _ => None,
        })
        .collect();
    assert_eq!(labels, ["Using helper()"]);
}

/// A copy of a doc comment has the same labels: the first shown keeps them.
#[tokio::test]
async fn copied_labels_are_given_once() {
    let docs = "Text.\n\n(how)=\n## How\n\nSo.\n\n(here)=\n\nThere.";
    let mut items = items_with(docs, json!([]));
    items[0]["members"][0]["docs"] = json!(docs);
    let out = build(&[("guide.md", PLACE)], json!({"items": items})).await;
    let (guide, diagnostics) = &out[0];
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let ids = |id: &str| -> Vec<Option<&str>> {
        block(guide, id)
            .descendants()
            .filter_map(|n| match n {
                Node::Section(s) => Some(s.id.as_deref()),
                Node::ObjectTarget(t) if t.domain == "std" => Some(Some(t.id.as_str())),
                _ => None,
            })
            .collect()
    };
    assert_eq!(ids("fk.pkg.f"), [Some("how"), Some("how"), Some("here")]);
    assert_eq!(ids("fk.pkg.helper"), [None]);
}

/// A link holds no other.
#[tokio::test]
async fn mentions_in_a_link_are_text() {
    let (found, text) = mentions(
        &format!("See [*the {}*](https://x.org).", placeholder(0)),
        &["helper()"],
    )
    .await;
    assert_eq!(found, ["the <helper()> -> https://x.org"]);
    assert_eq!(text, "See the <helper()>.");
}

/// A `std:ref` is no role of a plugin's: the site's resolver has the labels.
#[tokio::test]
async fn references_to_labels() {
    let node = |title: Value| {
        json!({
            "node": {"kind": "role", "domain": "std", "role": "ref", "target": "use", "title": title},
            "original": "\\ref use",
        })
    };
    let docs = format!("See {} and {}.", placeholder(0), placeholder(1));
    let out = build(
        &[("guide.md", PLACE)],
        json!({"items": items_with(&docs, json!([node(Value::Null), node(json!("How"))]))}),
    )
    .await;
    let (guide, diagnostics) = &out[0];
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let found: Vec<_> = block(guide, "fk.pkg.f")
        .descendants()
        .filter_map(|n| match n {
            Node::PendingReference(r) => Some((
                format!("{}:{} {}", r.domain, r.role, r.target),
                r.explicit,
                plain_text(&r.children),
            )),
            _ => None,
        })
        .collect();
    assert_eq!(
        found,
        [
            ("std:ref use".to_owned(), false, String::new()),
            ("std:ref use".to_owned(), true, "How".to_owned()),
        ]
    );
}
