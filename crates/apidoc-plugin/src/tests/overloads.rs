//! Overloads: one item, with each documented one's signature and comment.

#![allow(clippy::unwrap_used, clippy::panic)]

use lsdocs_plugin_sdk::doctree::{Node, plain_text};
use lsdocs_plugin_sdk::testing::TestRun;
use serde_json::{Value, json};

use super::{block, build_run, lint};

const PLACE: &str = "```{fk:auto-function} pkg.f\n```\n";

/// An overload with parameters of these `types` and its comment.
fn overload(types: &[&str], docs: &str) -> Value {
    let params: Vec<Value> = types
        .iter()
        .enumerate()
        .map(|(i, ty)| json!({"name": format!("p{i}"), "ty": ty}))
        .collect();
    let mut out = json!({"kind": "function", "path": ["f"], "signature": {"params": params}});
    if !docs.is_empty() {
        out["docs"] = json!(docs);
    }
    out
}

/// `pkg.f` with `docs` of its own and `overloads`.
fn overloaded(docs: &str, overloads: Vec<Value>) -> Value {
    let mut out = json!({"kind": "function", "path": ["pkg", "f"], "overloads": overloads});
    if !docs.is_empty() {
        out["docs"] = json!(docs);
    }
    out
}

async fn run(style: &str, members: Vec<Value>, place: &str) -> TestRun {
    let options = json!({"doc_style": style, "items": [
        {"kind": "module", "path": ["pkg"], "members": members}
    ]});
    build_run(&[("guide.md", place)], options).await
}

fn warnings(out: &TestRun) -> Vec<String> {
    out.documents
        .iter()
        .flat_map(|(_, d)| d)
        .chain(&out.project_diagnostics)
        .map(|d| d.message.clone())
        .collect()
}

/// What is shown for `anchor`: signatures and code, paragraphs, terms and
/// the titles of admonitions.
fn lines(out: &TestRun, anchor: &str) -> Vec<String> {
    block(&out.documents[0].0, anchor)
        .descendants()
        .filter_map(|n| match n {
            Node::Paragraph(p) => Some(plain_text(&p.children)),
            Node::DefinitionTerm(t) => Some(format!("{}:", plain_text(&t.children))),
            Node::CodeBlock(c) => Some(format!("|{}", c.value.trim_end())),
            Node::Admonition(a) => a.title.clone().map(|t| format!("!{t}")),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn each_comment_is_shown_below_its_signature() {
    let overloads = vec![
        overload(&["int"], "By an integer.\n\\param p0 Steps."),
        overload(&["Vec"], "By a vector.\n\\param p0 Where."),
    ];
    let out = run("doxygen", vec![overloaded("", overloads)], PLACE).await;
    assert_eq!(warnings(&out), [""; 0]);
    assert_eq!(
        lines(&out, "fk.pkg.f"),
        [
            "|f(p0: int)",
            "By an integer.",
            "Parameters",
            "p0:",
            "Steps.",
            "|f(p0: Vec)",
            "By a vector.",
            "Parameters",
            "p0:",
            "Where.",
        ]
    );
}

#[tokio::test]
async fn layouts() {
    let (a, b, c) = (["A"], ["B"], ["C"]);
    for (own, docs, expected) in [
        // One comment, or none: all signatures, then that.
        ("", ["", "", ""], &["|f(p0: A)\nf(p0: B)\nf(p0: C)"][..]),
        (
            "",
            ["", "Two.", ""],
            &["|f(p0: A)\nf(p0: B)\nf(p0: C)", "Two."],
        ),
        (
            "Own.",
            ["", "", ""],
            &["|f(p0: A)\nf(p0: B)\nf(p0: C)", "Own."],
        ),
        // One without is with the one before it, or the first that has one.
        (
            "",
            ["One.", "", "Three."],
            &["|f(p0: A)\nf(p0: B)", "One.", "|f(p0: C)", "Three."],
        ),
        (
            "",
            ["", "Two.", "Three."],
            &["|f(p0: A)\nf(p0: B)", "Two.", "|f(p0: C)", "Three."],
        ),
        // Below an introduction, only those with a comment again.
        (
            "Own.",
            ["", "Two.", ""],
            &["|f(p0: A)\nf(p0: B)\nf(p0: C)", "Own.", "|f(p0: B)", "Two."],
        ),
    ] {
        let overloads = vec![
            overload(&a, docs[0]),
            overload(&b, docs[1]),
            overload(&c, docs[2]),
        ];
        let out = run("plain", vec![overloaded(own, overloads)], PLACE).await;
        assert_eq!(warnings(&out), [""; 0]);
        assert_eq!(lines(&out, "fk.pkg.f"), expected, "{own} {docs:?}");
    }
}

/// What is deprecated is that overload, and no other beside it.
#[tokio::test]
async fn deprecation_is_of_one_overload() {
    let mut old = overload(&["A"], "");
    old["deprecated"] = json!("Use B.");
    let overloads = vec![old.clone(), overload(&["B"], "")];
    let out = run("plain", vec![overloaded("", overloads)], PLACE).await;
    let expected = ["|f(p0: A)", "!Deprecated", "Use B.", "|f(p0: B)"];
    assert_eq!(lines(&out, "fk.pkg.f"), expected);
    let overloads = vec![overload(&["B"], ""), old, overload(&["C"], "C.")];
    let out = run("plain", vec![overloaded("", overloads)], PLACE).await;
    assert_eq!(
        lines(&out, "fk.pkg.f"),
        [
            "|f(p0: B)",
            "|f(p0: A)",
            "!Deprecated",
            "Use B.",
            "|f(p0: C)",
            "C."
        ]
    );
}

/// Findings and references in every comment count, each in its own file.
#[tokio::test]
async fn comments_are_read_where_they_are() {
    let docs = "Use see:fk:func:`helper` here, :fk:func:`helper`.";
    let at = |file: &str, start: u32| {
        let mut one = overload(&["A"], docs);
        one["docs_map"] = json!(lsdocs_apidoc::docs_map_of_lines(docs, &[start]));
        one["location"] = json!({"file": file, "line": 1});
        one
    };
    let mut f = overloaded("", vec![at("src/a.fk", 100), at("src/b.fk", 200)]);
    f["location"] = json!({"file": "src/a.fk", "line": 1});
    let helper = json!({"kind": "function", "path": ["pkg", "helper"], "docs": "Helps."});
    let options = json!({"doc_format": "rst", "items": [
        {"kind": "module", "path": ["pkg"], "members": [helper, f]}
    ]});
    let place = format!("{PLACE}\n```{{fk:auto-function}} pkg.helper\n```\n");
    let out = build_run(&[("guide.md", &place)], options).await;
    let links = block(&out.documents[0].0, "fk.pkg.f")
        .descendants()
        .filter(|n| matches!(n, Node::Link(_)))
        .count();
    assert!(links >= 2, "{out:?}");
    let mut found: Vec<(String, u32)> = lint(&out).into_iter().map(|f| (f.1, f.2)).collect();
    found.sort();
    let expected = [("src/a.fk".to_owned(), 107), ("src/b.fk".to_owned(), 207)];
    assert_eq!(found, expected);
}

/// Directives in any overload's comment are expanded.
#[tokio::test]
async fn directives_in_a_later_comment() {
    let place = "Two.\n\n```{fk:auto-function} pkg.g\n```";
    let f = overloaded("", vec![overload(&["A"], "One."), overload(&["B"], place)]);
    let g = json!({"kind": "function", "path": ["pkg", "g"], "docs": "G."});
    let out = run("plain", vec![f, g], PLACE).await;
    assert_eq!(warnings(&out), [""; 0]);
    assert_eq!(lines(&out, "fk.pkg.g"), ["|g()", "G."]);
}

/// One row, about the function or else the first overload that says
/// something; a tag in any comment, or on any overload, counts.
#[tokio::test]
async fn summary_and_groups() {
    let mut two = overload(&["B"], "Two.\n\n:group: b");
    two["groups"] = json!(["c"]);
    let f = overloaded("", vec![overload(&["A"], ":group: a"), two]);
    let place = "```{fk:auto-module} pkg\n:no-members:\n:with-summary:\n```\n";
    let out = run("plain", vec![f.clone()], place).await;
    assert_eq!(warnings(&out), [""; 0]);
    let text = plain_text(&out.documents[0].0.children);
    assert_eq!(text.matches("Two.").count(), 1, "{text}");
    for group in ["a", "b", "c"] {
        let place = format!("```{{fk:auto-group}} {group}\n```\n");
        let out = run("plain", vec![f.clone()], &place).await;
        assert_eq!(warnings(&out), [""; 0], "{group}");
        block(&out.documents[0].0, "fk.pkg.f");
    }
}

fn copying(docs: &str) -> Vec<Value> {
    let overloads = vec![
        overload(&["char"], "Of a char."),
        overload(&["const std::string &", "int"], "Of a string."),
        overload(&["Map<int, char>"], "Of a map."),
        overload(&["long"], ""),
    ];
    let mut f = overloaded("", overloads);
    f["path"] = json!(["pkg", "add"]);
    vec![
        f,
        json!({"kind": "function", "path": ["pkg", "f"], "docs": docs}),
    ]
}

#[tokio::test]
async fn copies_name_an_overload() {
    for (name, expected) in [
        ("add", "Of a char."),
        ("add()", "Of a char."),
        ("add(char)", "Of a char."),
        ("add(const std::string&, int)", "Of a string."),
        (
            "pkg::add(const std::string & text, int n = 3)",
            "Of a string.",
        ),
        // As the source around it may write it.
        ("add(string&, int)", "Of a string."),
        ("add(Map<int,char>)", "Of a map."),
    ] {
        let members = copying(&format!("\\copydoc {name}"));
        let out = run("doxygen", members, PLACE).await;
        assert_eq!(warnings(&out), [""; 0], "{name}");
        assert_eq!(lines(&out, "fk.pkg.f")[1..], [expected], "{name}");
    }
    let out = run("doxygen", copying("\\copydoc add(float)"), PLACE).await;
    assert_eq!(
        warnings(&out),
        [
            "`pkg.f`: no overload `add(float)`, so the documentation of the first one that has any is copied"
        ]
    );
    assert_eq!(lines(&out, "fk.pkg.f")[1..], ["Of a char."]);
}

/// A comment may be that of another overload of the same function.
#[tokio::test]
async fn copies_between_overloads() {
    let overloads = vec![
        overload(&["A"], "One."),
        overload(&["B"], "\\copydoc f(A)\nTwo."),
    ];
    let out = run("doxygen", vec![overloaded("", overloads)], PLACE).await;
    assert_eq!(warnings(&out), [""; 0]);
    let expected = ["|f(p0: A)", "One.", "|f(p0: B)", "One.", "Two."];
    assert_eq!(lines(&out, "fk.pkg.f"), expected);
    let own = vec![overload(&["A"], "\\copydoc f(A)")];
    let out = run("doxygen", vec![overloaded("", own)], PLACE).await;
    assert_eq!(warnings(&out), ["`pkg.f`: copies its own documentation"]);
}

/// What an overload overrides is the one with its parameters.
#[tokio::test]
async fn overrides_by_parameters() {
    let method = |class: &str, docs: [&str; 2]| {
        let mut m = overloaded(
            "",
            vec![overload(&["A"], docs[0]), overload(&["B"], docs[1])],
        );
        m["kind"] = json!("method");
        m["path"] = json!(["pkg", class, "f"]);
        m
    };
    let members = vec![
        json!({"kind": "class", "path": ["pkg", "Base"], "members": [method("Base", ["One.", "Two."])]}),
        json!({"kind": "class", "path": ["pkg", "K"], "bases": ["Base"],
            "members": [method("K", ["Mine.", "{@inheritDoc}"])]}),
    ];
    let out = run("jsdoc", members, "```{fk:auto-method} pkg.K.f\n```\n").await;
    assert_eq!(warnings(&out), [""; 0]);
    let expected = ["|f(p0: A)", "Mine.", "|f(p0: B)", "Two."];
    assert_eq!(lines(&out, "fk.pkg.K.f"), expected);
}
