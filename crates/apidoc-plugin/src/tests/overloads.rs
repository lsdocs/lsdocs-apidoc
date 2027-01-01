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
/// the titles (else the kinds) of admonitions.
fn lines(out: &TestRun, anchor: &str) -> Vec<String> {
    block(&out.documents[0].0, anchor)
        .descendants()
        .filter_map(|n| match n {
            Node::Paragraph(p) => Some(plain_text(&p.children)),
            Node::DefinitionTerm(t) => Some(format!("{}:", plain_text(&t.children))),
            Node::CodeBlock(c) => Some(format!("|{}", c.value.trim_end())),
            Node::Admonition(a) => Some(format!("!{}", a.title.as_ref().unwrap_or(&a.kind))),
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
    let expected = ["|f(p0: A)", "!deprecated", "Use B.", "|f(p0: B)"];
    assert_eq!(lines(&out, "fk.pkg.f"), expected);
    let overloads = vec![overload(&["B"], ""), old, overload(&["C"], "C.")];
    let out = run("plain", vec![overloaded("", overloads)], PLACE).await;
    assert_eq!(
        lines(&out, "fk.pkg.f"),
        [
            "|f(p0: B)",
            "|f(p0: A)",
            "!deprecated",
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
            "`pkg.f`: no single overload matches `add(float)`, so the documentation of the first one that has any is copied"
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

/// `pkg.add` with these overloads, and `pkg.f` with `docs`.
async fn copy_from(style: &str, own: &str, sets: &[(&[&str], &str)], docs: &str) -> TestRun {
    let overloads = sets.iter().map(|(t, d)| overload(t, d)).collect();
    let mut add = overloaded(own, overloads);
    add["path"] = json!(["pkg", "add"]);
    let f = json!({"kind": "function", "path": ["pkg", "f"], "docs": docs});
    run(style, vec![add, f], PLACE).await
}

/// A word of a type is not taken for the parameter's name.
#[tokio::test]
async fn copies_tell_types_apart() {
    let sets: &[(&[&str], &str)] = &[
        (&["long"], "Long."),
        (&["long long"], "Longer."),
        (&["unsigned"], "Unsigned."),
        (&["unsigned int"], "Unsigned int."),
        (&["void (*)(int, char)"], "Callback."),
        (&["int[3]"], "Array."),
    ];
    for (name, expected) in [
        ("add(long long)", "Longer."),
        ("add(long n)", "Long."),
        ("add(unsigned int)", "Unsigned int."),
        ("add(void (*done)(int, char))", "Callback."),
        ("add(int a[3])", "Array."),
    ] {
        let out = copy_from("doxygen", "", sets, &format!("\\copydoc {name}")).await;
        assert_eq!(warnings(&out), [""; 0], "{name}");
        assert_eq!(lines(&out, "fk.pkg.f")[1..], [expected], "{name}");
    }
}

/// One without a comment has the one it is shown with.
#[tokio::test]
async fn copies_of_an_undocumented_overload() {
    let sets: &[(&[&str], &str)] = &[
        (&["A"], ""),
        (&["B"], "B."),
        (&["C"], "C."),
        (&["D"], ""),
        (&["E"], ""),
        (&["E"], "Const E."),
    ];
    for (own, name, expected) in [
        ("", "add(A)", "B."),
        ("", "add(D)", "C."),
        ("", "add(E)", "Const E."),
        ("Own.", "add(D)", "Own."),
        ("Own.", "add(B)", "B."),
        ("Own.", "add", "Own."),
    ] {
        let out = copy_from("doxygen", own, sets, &format!("\\copydoc {name}")).await;
        assert_eq!(warnings(&out), [""; 0], "{name}");
        assert_eq!(lines(&out, "fk.pkg.f")[1..], [expected], "{own} {name}");
    }
}

/// TSDoc's selectors are not parameters.
#[tokio::test]
async fn selectors_are_not_parameters() {
    let sets: &[(&[&str], &str)] = &[(&["A"], "One."), (&["B"], "Two.")];
    for name in ["(add:1)", "pkg.(add:instance)"] {
        let out = copy_from("jsdoc", "", sets, &format!("{{@inheritDoc {name}}}")).await;
        assert_eq!(warnings(&out), [""; 0], "{name}");
        assert_eq!(lines(&out, "fk.pkg.f")[1..], ["One."], "{name}");
    }
}

/// An introduction is that of what is overridden, not of the overload
/// without parameters.
#[tokio::test]
async fn an_introduction_is_inherited() {
    let method = |class: &str, own: &str, docs: &str| {
        let mut m = overloaded(own, vec![overload(&[], docs), overload(&["B"], "")]);
        m["kind"] = json!("method");
        m["path"] = json!(["pkg", class, "f"]);
        m
    };
    let members = vec![
        json!({"kind": "class", "path": ["pkg", "Base"], "members": [method("Base", "Intro.", "Zero.")]}),
        json!({"kind": "class", "path": ["pkg", "K"], "bases": ["Base"],
            "members": [method("K", "{@inheritDoc}", "")]}),
    ];
    let out = run("jsdoc", members, "```{fk:auto-method} pkg.K.f\n```\n").await;
    assert_eq!(warnings(&out), [""; 0]);
    assert_eq!(lines(&out, "fk.pkg.K.f"), ["|f()\nf(p0: B)", "Intro."]);
}

/// The name and parameters of the overload itself are those of what it is
/// named after.
#[tokio::test]
async fn an_overload_copies_an_outer_function() {
    let mut m = overloaded(
        "",
        vec![overload(&["A"], "\\copydoc f(A)"), overload(&["B"], "Two.")],
    );
    m["kind"] = json!("method");
    m["path"] = json!(["pkg", "K", "f"]);
    let members = vec![
        json!({"kind": "function", "path": ["pkg", "f"], "docs": "Outer."}),
        json!({"kind": "class", "path": ["pkg", "K"], "members": [m]}),
    ];
    let out = run("doxygen", members, "```{fk:auto-method} pkg.K.f\n```\n").await;
    assert_eq!(warnings(&out), [""; 0]);
    let expected = ["|f(p0: A)", "Outer.", "|f(p0: B)", "Two."];
    assert_eq!(lines(&out, "fk.pkg.K.f"), expected);
}

#[tokio::test]
async fn private_overloads_are_left_out() {
    let mut hidden = overload(&["B"], "Hidden.\n\\ingroup g");
    hidden["visibility"] = json!("private");
    let f = overloaded("", vec![overload(&["A"], "One."), hidden.clone()]);
    let mut gone = overloaded("", vec![hidden]);
    gone["path"] = json!(["pkg", "gone"]);
    let place = format!("{PLACE}\n```{{fk:auto-group}} g\n```\n");
    let members = json!([{"kind": "module", "path": ["pkg"], "members": [f, gone]}]);
    for (private, expected) in [
        (false, &["|f(p0: A)", "One."][..]),
        (true, &["|f(p0: A)", "One.", "|f(p0: B)", "Hidden."]),
    ] {
        let options = json!({"doc_style": "doxygen", "private": private, "items": members});
        let out = build_run(&[("guide.md", &place)], options).await;
        assert_eq!(lines(&out, "fk.pkg.f"), expected);
        let shown = format!("{:?}", out.documents[0].0).contains("fk.pkg.gone");
        assert_eq!(shown, private);
        assert_eq!(warnings(&out).is_empty(), private);
    }
}

/// Problems of directives in the comment of an overload in another file:
/// in that file, and once.
#[tokio::test]
async fn directives_in_another_file_have_a_place() {
    let docs = "Two.\n\n```{fk:auto-function} pkg.none\n```\n\n```{fk:auto-function} pkg.g\n```\n\n```{fk:auto-function} pkg.g\n```";
    let mut start = 200;
    let starts: Vec<u32> = docs
        .split_inclusive('\n')
        .map(|l| {
            start += u32::try_from(l.len()).unwrap();
            start - u32::try_from(l.len()).unwrap()
        })
        .collect();
    let mut second = overload(&["B"], docs);
    second["docs_map"] = json!(lsdocs_apidoc::docs_map_of_lines(docs, &starts));
    let found = |file: &'static str| {
        second["location"] = json!({"file": file, "line": 1});
        let mut f = overloaded("", vec![overload(&["A"], "One."), second.clone()]);
        f["location"] = json!({"file": "src/a.fk", "line": 1});
        let g = json!({"kind": "function", "path": ["pkg", "g"], "docs": "G."});
        let options = json!({"items": [{"kind": "module", "path": ["pkg"], "members": [f, g]}]});
        async move {
            let out = build_run(&[("a.md", PLACE), ("b.md", PLACE)], options).await;
            let mut found: Vec<_> = out
                .documents
                .iter()
                .flat_map(|(_, d)| d)
                .chain(&out.project_diagnostics)
                // About the pages, not the comment.
                .filter(|d| !d.message.contains("`pkg.f` is already placed"))
                .map(|d| {
                    assert_eq!(d.source.as_deref(), Some(file), "{d:?}");
                    (d.message.clone(), d.span.unwrap().start)
                })
                .collect();
            found.sort();
            found
        }
    };
    let mut found = found;
    let same = found("src/a.fk").await;
    assert!(same.iter().any(|(m, _)| m.contains("no item named")));
    assert!(same.iter().any(|(m, _)| m.contains("already placed")));
    assert!(same.iter().all(|(_, at)| *at >= 200), "{same:?}");
    assert_eq!(found("src/b.fk").await, same);
}

/// A scope set in one comment ends with it.
#[tokio::test]
async fn scopes_end_with_the_comment() {
    let one = "One.\n\n```{fk:current-module} pkg.sub\n```\n\nSee {fk:func}`g`.";
    let f = overloaded(
        "",
        vec![
            overload(&["A"], one),
            overload(&["B"], "```{fk:auto-function} g\n```"),
        ],
    );
    let g = json!({"kind": "function", "path": ["pkg", "g"], "docs": "Right."});
    let sub = json!({"kind": "module", "path": ["pkg", "sub"], "members": [
        {"kind": "function", "path": ["pkg", "sub", "g"], "docs": "Wrong."}
    ]});
    let out = run("plain", vec![f, g, sub], PLACE).await;
    assert_eq!(warnings(&out), [""; 0]);
    assert_eq!(lines(&out, "fk.pkg.g"), ["|g()", "Right."]);
    // No marks are left.
    let text = format!("{:?}", out.documents[0].0);
    assert!(!text.contains("api-overload") && !text.contains("api-scope"));
}

/// The tags of the comments not shown of an item declared several times.
#[tokio::test]
async fn tags_of_merged_comments_count() {
    let mut twice = json!({"kind": "class", "path": ["pkg", "K"], "docs": "K."});
    twice["merged_docs"] = json!(["Also.\n\n:group: more"]);
    let out = run("plain", vec![twice], "```{fk:auto-group} more\n```\n").await;
    assert_eq!(warnings(&out), [""; 0]);
    assert_eq!(lines(&out, "fk.pkg.K")[1..], ["K."]);
}

/// They are the item's other declarations, not of the file the shown one is
/// from.
#[tokio::test]
async fn merged_comments_have_the_syntax_of_the_item() {
    let twice = json!({
        "kind": "class", "path": ["pkg", "K"], "docs": "K.", "docs_file": "other/base.fk",
        "merged_docs": ["Also.\n\n@ingroup more"], "location": {"file": "src/a.fk", "line": 1}
    });
    let options = json!({
        "doc_style": "doxygen", "paths": ["src", {"path": "other", "doc_style": "plain"}],
        "items": [{"kind": "module", "path": ["pkg"], "members": [twice]}]
    });
    let page = "```{fk:auto-group} more\n```\n";
    let out = build_run(&[("guide.md", page)], options).await;
    assert_eq!(warnings(&out), [""; 0]);
    assert_eq!(lines(&out, "fk.pkg.K")[1..], ["K."]);
}

/// A file that no entry names is read as the item's own is.
#[tokio::test]
async fn a_comment_from_a_file_without_settings() {
    let f = json!({
        "kind": "class", "path": ["pkg", "K"], "docs": "K.\n\n@ingroup more",
        "docs_file": "other/base.fk", "location": {"file": "src/a.fk", "line": 1}
    });
    let options = json!({
        "doc_style": "plain", "paths": [{"path": "src", "doc_style": "doxygen"}],
        "items": [{"kind": "module", "path": ["pkg"], "members": [f]}]
    });
    let page = "```{fk:auto-group} more\n```\n";
    let out = build_run(&[("guide.md", page)], options).await;
    assert_eq!(warnings(&out), [""; 0]);
    assert_eq!(lines(&out, "fk.pkg.K")[1..], ["K."]);
}

/// An arrow in a type is no default.
#[tokio::test]
async fn overrides_with_arrow_types() {
    let method = |class: &str, docs: [&str; 2]| {
        let mut m = overloaded(
            "",
            vec![
                overload(&["\"a\"", "(e: A) => void"], docs[0]),
                overload(&["\"b\"", "(e: B) => void"], docs[1]),
            ],
        );
        m["kind"] = json!("method");
        m["path"] = json!(["pkg", class, "f"]);
        m
    };
    let members = vec![
        json!({"kind": "class", "path": ["pkg", "Base"], "members": [method("Base", ["On a.", "On b."])]}),
        json!({"kind": "class", "path": ["pkg", "K"], "bases": ["Base"],
            "members": [method("K", ["Mine.", "{@inheritDoc}"])]}),
    ];
    let out = run("jsdoc", members, "```{fk:auto-method} pkg.K.f\n```\n").await;
    assert_eq!(warnings(&out), [""; 0]);
    assert_eq!(lines(&out, "fk.pkg.K.f")[3..], ["On b."]);
}

#[tokio::test]
async fn scopes_end_with_the_introduction() {
    let own = "Own.\n\n```{fk:current-module} pkg.sub\n```\n\nMore.";
    let f = overloaded(own, vec![overload(&["A"], "```{fk:auto-function} g\n```")]);
    let g = json!({"kind": "function", "path": ["pkg", "g"], "docs": "Right."});
    let sub = json!({"kind": "module", "path": ["pkg", "sub"], "members": [
        {"kind": "function", "path": ["pkg", "sub", "g"], "docs": "Wrong."}
    ]});
    let out = run("plain", vec![f, g, sub], PLACE).await;
    assert_eq!(warnings(&out), [""; 0]);
    assert_eq!(lines(&out, "fk.pkg.g"), ["|g()", "Right."]);
}

/// The comment of a private overload is copied only when it is named.
#[tokio::test]
async fn copies_pass_over_private_overloads() {
    let mut secret = overload(&["P"], "Secret.");
    secret["visibility"] = json!("private");
    let overloads = vec![secret, overload(&["A"], ""), overload(&["B"], "B.")];
    let mut add = overloaded("", overloads);
    add["path"] = json!(["pkg", "add"]);
    for (name, expected) in [("add", "B."), ("add(A)", "B."), ("add(P)", "Secret.")] {
        let f =
            json!({"kind": "function", "path": ["pkg", "f"], "docs": format!("\\copydoc {name}")});
        let out = run("doxygen", vec![add.clone(), f], PLACE).await;
        assert_eq!(warnings(&out), [""; 0], "{name}");
        assert_eq!(lines(&out, "fk.pkg.f")[1..], [expected], "{name}");
    }
}

/// The first word is of the type, never the name.
#[tokio::test]
async fn a_name_is_never_first() {
    let sets: &[(&[&str], &str)] = &[(&["Name"], "Name."), (&["Vec"], "Vec.")];
    let out = copy_from("doxygen", "", sets, "\\copydoc add(Vec Name)").await;
    assert_eq!(warnings(&out), [""; 0]);
    assert_eq!(lines(&out, "fk.pkg.f")[1..], ["Vec."]);
}

/// A comment that is in another file than its item, such as that of a method
/// it overrides, is read there: its problems and its syntax.
#[tokio::test]
async fn a_comment_from_another_file() {
    let docs = "Use see:fk:func:`helper` here, :fk:func:`helper`.";
    let mut g = json!({
        "kind": "function", "path": ["pkg", "g"], "docs": docs,
        "docs_map": lsdocs_apidoc::docs_map_of_lines(docs, &[200]),
        "docs_file": "other/base.fk", "location": {"file": "src/a.fk", "line": 1}
    });
    let build = |g: &Value| {
        let helper = json!({"kind": "function", "path": ["pkg", "helper"], "docs": "Helps."});
        let options = json!({"paths": [{"path": "other", "doc_format": "rst"}], "items": [
            {"kind": "module", "path": ["pkg"], "members": [helper, g]}
        ]});
        async move {
            let place =
                "```{fk:auto-function} pkg.g\n```\n\n```{fk:auto-function} pkg.helper\n```\n";
            build_run(&[("guide.md", place)], options).await
        }
    };
    let out = build(&g).await;
    let found: Vec<(String, u32)> = lint(&out).into_iter().map(|f| (f.1, f.2)).collect();
    assert_eq!(found, [("other/base.fk".to_owned(), 207)]);
    let links = |out: &TestRun| {
        let nodes = block(&out.documents[0].0, "fk.pkg.g").descendants();
        nodes.filter(|n| matches!(n, Node::Link(_))).count()
    };
    // The role is one of rST only.
    assert_eq!(links(&out), 1);
    // That of an overload too.
    let mut f = overload(&["A"], docs);
    f["docs_map"] = g["docs_map"].clone();
    f["docs_file"] = g["docs_file"].take();
    f["location"] = g["location"].clone();
    let g = json!({"kind": "function", "path": ["pkg", "g"], "overloads": [f], "location": g["location"]});
    let out = build(&g).await;
    let found: Vec<(String, u32)> = lint(&out).into_iter().map(|f| (f.1, f.2)).collect();
    assert_eq!(found, [("other/base.fk".to_owned(), 207)]);
    assert_eq!(links(&out), 1);
}
