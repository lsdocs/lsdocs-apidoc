//! Doc comments in the Doxygen and JSDoc styles, as shown.

#![allow(clippy::unwrap_used, clippy::panic)]

use lsdocs_apidoc::placeholder;
use lsdocs_plugin_sdk::doctree::{Node, plain_text};
use serde_json::{Value, json};

use super::{block, build, build_run, links, lint};

const PLACE: &str = "```{fk:auto-function} pkg.f\n```\n\n```{fk:auto-function} pkg.helper\n```\n";

/// The options for `pkg.f` with `docs` in `style`; its first token is a
/// reference to `pkg.helper`, written `{@link helper}`.
fn options(docs: &str, style: &str) -> Value {
    json!({"doc_style": style, "items": [{
        "kind": "module",
        "path": ["pkg"],
        "members": [
            {"kind": "function", "path": ["pkg", "helper"]},
            {"kind": "function", "path": ["pkg", "f"], "docs": docs, "docs_nodes": [{
                "node": {"kind": "role", "domain": "fk", "role": "func", "target": "helper"},
                "original": "{@link helper}",
            }]},
        ]
    }]})
}

/// The nodes shown for `docs` after the signature and its target.
async fn shown(docs: &str, style: &str) -> Vec<Node> {
    let out = build(&[("guide.md", PLACE)], options(docs, style)).await;
    let (guide, diagnostics) = &out[0];
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    block(guide, "fk.pkg.f").children()[2..].to_vec()
}

/// The text of each paragraph, term, description and code block.
fn lines(nodes: &[Node]) -> Vec<String> {
    nodes
        .iter()
        .flat_map(Node::descendants)
        .filter_map(|n| match n {
            Node::Paragraph(p) => Some(plain_text(&p.children)),
            Node::DefinitionTerm(t) => Some(format!("{}:", plain_text(&t.children))),
            Node::CodeBlock(c) => Some(format!(
                "{}|{}",
                c.language.as_deref().unwrap_or_default(),
                c.value.trim_end()
            )),
            _ => None,
        })
        .collect()
}

fn inline_codes(nodes: &[Node]) -> Vec<String> {
    nodes
        .iter()
        .flat_map(Node::descendants)
        .filter_map(|n| match n {
            Node::InlineCode(c) => Some(c.value.clone()),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn the_preset_is_sent() {
    let docs = "Use \\c foo and {@code bar}.\n\n@param x See \\c foo and {@code bar}.";
    let found = |style| async move { inline_codes(&shown(docs, style).await) };
    assert_eq!(found("doxygen").await, ["foo", "foo"]);
    assert_eq!(found("jsdoc").await, ["bar", "bar"]);
    assert!(found("google").await.is_empty());
}

#[tokio::test]
async fn doxygen_parts_render() {
    let docs = "\\brief Reads.\n\\param[in,out] buf The buffer.\n\\param n Count.\n\n\
                More.\n\\return Bytes read.\n\\retval -1 Failed.\n\\pre Open.";
    assert_eq!(
        lines(&shown(docs, "doxygen").await),
        [
            "Reads.",
            "More.",
            "Parameters",
            "buf (in, out):",
            "The buffer.",
            "n:",
            "Count.",
            "Returns",
            ":",
            "Bytes read.",
            "Return values",
            "-1:",
            "Failed.",
            "Precondition",
            "Open.",
        ]
    );
}

#[tokio::test]
async fn jsdoc_parts_render() {
    let docs = "Adds.\n@param {string} [name=x y] The name.\n@param [opts] Options.\n\
                @defaultValue 3\n\
                @example Adding\n```sh\nadd\n```\n\
                @example\nf(1)\n@Foo()\n";
    assert_eq!(
        lines(&shown(docs, "jsdoc").await),
        [
            "Adds.",
            "Default: 3",
            "Parameters",
            "name (string, optional, default: x y):",
            "The name.",
            "opts (optional):",
            "Options.",
            "Examples",
            "Adding",
            "sh|add",
            "text|f(1)\n@Foo()",
        ]
    );
    // Markup in a default is read.
    let docs = "Adds.\n@defaultValue The `x` of the *parent*.";
    let nodes = shown(docs, "jsdoc").await;
    assert_eq!(lines(&nodes), ["Adds.", "Default: The x of the parent."]);
    assert_eq!(inline_codes(&nodes), ["x"]);
}

#[tokio::test]
async fn references_in_what_the_framework_shows() {
    let token = placeholder(0);
    for docs in [
        format!("@throws {token} On x."),
        format!("@throws {{{token}}} On x."),
        format!("@param {{Array<{token}>}} x X."),
        format!("@see {token} for more"),
        format!("@example The {token}\n```sh\na\n```"),
        format!("@since 1.2, see {token}"),
        format!("@defaultValue {token}"),
    ] {
        let nodes = shown(&docs, "jsdoc").await;
        assert_eq!(links(&nodes), ["helper() -> #fk.pkg.helper"], "{docs}");
        let text = serde_json::to_string(&nodes).unwrap();
        assert!(!text.contains('\u{E000}'), "{text}");
    }
}

#[tokio::test]
async fn references_as_written_where_no_link_fits() {
    let token = placeholder(0);
    for docs in [
        format!("@example\nf(); // {token}"),
        format!("@param [x={token}] X."),
    ] {
        let nodes = shown(&docs, "jsdoc").await;
        assert!(links(&nodes).is_empty());
        let text = lines(&nodes).join("\n");
        assert!(text.contains("{@link helper}"), "{text}");
        assert!(!text.contains('\u{E000}'), "{text}");
    }
}

#[tokio::test]
async fn body_after_a_section_is_located() {
    // Each line of the comment starts 4 bytes in, on lines of 100.
    let docs = "Reads.\n\\param x X.\n\nUse see:fk:func:`helper` here.";
    let at: Vec<u32> = (0..4).map(|i| i * 100 + 4).collect();
    let mut options = options(docs, "doxygen");
    options["doc_format"] = json!("rst");
    let f = &mut options["items"][0]["members"][1];
    f["docs_map"] = json!(lsdocs_apidoc::docs_map_of_lines(docs, &at));
    f["location"] = json!({"file": "src/pkg.fk", "line": 1});
    let out = build_run(&[("guide.md", PLACE)], options).await;
    let found = lint(&out);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "role-glued-to-text");
    assert_eq!(found[0].2, 304 + 7);
}

/// In reStructuredText, `~~~` underlines a heading: it hides no tag.
#[tokio::test]
async fn tags_after_a_heading_in_restructuredtext() {
    let mut options = options("Details\n~~~~~~~\n\nText.\n\n@param x X.", "jsdoc");
    options["doc_format"] = json!("rst");
    let out = build(&[("guide.md", PLACE)], options).await;
    let shown = lines(block(&out[0].0, "fk.pkg.f").children());
    assert!(shown.contains(&"Parameters".to_owned()), "{shown:?}");
}

#[tokio::test]
async fn related_items_render() {
    let token = placeholder(0);
    let docs =
        format!("@see helper(), https://example.com\n@see The *docs* of {token}.\n@see helper");
    let nodes = shown(&docs, "jsdoc").await;
    assert_eq!(
        lines(&nodes),
        [
            "See also",
            "helper(), https://example.com, The docs of helper()., helper"
        ]
    );
    assert_eq!(
        links(&nodes),
        [
            "helper() -> #fk.pkg.helper",
            "https://example.com -> https://example.com",
            "helper() -> #fk.pkg.helper",
            "helper -> #fk.pkg.helper",
        ]
    );
}

#[tokio::test]
async fn sections_of_one_title_are_one() {
    let docs = "\\author Ann\n\\warning Hot.\n\\author Bo\n\\warning Wet.";
    assert_eq!(
        lines(&shown(docs, "doxygen").await),
        ["Author", "Ann", "Bo", "Hot.", "Wet."]
    );
}

/// The time to show a comment grows with its length, not its square.
#[tokio::test]
async fn a_long_comment_is_read_once() {
    let docs: String = (0..2000)
        .map(|i| format!("\\param p{i} The {i}.\n"))
        .collect();
    let mut options = options(&docs, "doxygen");
    let at: Vec<u32> = (0..2000).map(|i| i * 100).collect();
    let f = &mut options["items"][0]["members"][1];
    f["docs_map"] = json!(lsdocs_apidoc::docs_map_of_lines(&docs, &at));
    f["location"] = json!({"file": "src/pkg.fk", "line": 1});
    let start = std::time::Instant::now();
    build(&[("guide.md", PLACE)], options).await;
    assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
}
