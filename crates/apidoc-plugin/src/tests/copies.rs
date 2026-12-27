//! Documentation copied from other items: `\copydoc` and `{@inheritDoc}`.

#![allow(clippy::unwrap_used, clippy::panic)]

use lsdocs_apidoc::placeholder;
use lsdocs_plugin_sdk::doctree::{Node, plain_text};
use lsdocs_plugin_sdk::testing::TestRun;
use serde_json::{Value, json};

use super::{block, build_run, links};

fn function(path: &[&str], docs: &str) -> Value {
    json!({"kind": "function", "path": path, "docs": docs})
}

fn class(name: &str, bases: &[&str], docs: &str, members: &[(&str, &str)]) -> Value {
    let members: Vec<Value> = members
        .iter()
        .map(
            |(member, docs)| json!({"kind": "method", "path": ["pkg", name, member], "docs": docs}),
        )
        .collect();
    json!({"kind": "class", "path": ["pkg", name], "bases": bases, "docs": docs, "members": members})
}

async fn run(style: &str, members: Vec<Value>, place: &str) -> TestRun {
    let options = json!({"doc_style": style, "items": [
        {"kind": "module", "path": ["pkg"], "members": members}
    ]});
    build_run(&[("guide.md", place)], options).await
}

/// Every warning's message.
fn warnings(out: &TestRun) -> Vec<String> {
    out.documents
        .iter()
        .flat_map(|(_, d)| d)
        .chain(&out.project_diagnostics)
        .map(|d| d.message.clone())
        .collect()
}

/// The paragraphs, terms and code blocks shown for `anchor`.
fn lines(out: &TestRun, anchor: &str) -> Vec<String> {
    block(&out.documents[0].0, anchor).children()[2..]
        .iter()
        .flat_map(Node::descendants)
        .filter_map(|n| match n {
            Node::Paragraph(p) => Some(plain_text(&p.children)),
            Node::DefinitionTerm(t) => Some(format!("{}:", plain_text(&t.children))),
            Node::CodeBlock(c) => Some(c.value.trim_end().to_owned()),
            _ => None,
        })
        .collect()
}

const PLACE_F: &str = "```{fk:auto-function} pkg.f\n```\n";

#[tokio::test]
async fn doxygen_copies() {
    let source = "\\brief Adds.\n\nSlowly.\n\\param a One.\n\\ingroup io";
    for (docs, expected) in [
        (
            "\\copydoc add",
            &["Adds.", "Slowly.", "Parameters", "a:", "One."][..],
        ),
        (
            "@copydoc pkg::add(int, int)",
            &["Adds.", "Slowly.", "Parameters", "a:", "One."],
        ),
        ("\\copybrief add\nMine.", &["Adds.", "Mine."]),
        (
            "Mine.\n\\copydetails add",
            &["Mine.", "Slowly.", "Parameters", "a:", "One."],
        ),
        // After a tag, it is not that tag's text.
        (
            "\\return It.\n\\copybrief add",
            &["Adds.", "Returns", ":", "It."],
        ),
        // Twice removed.
        ("\\copydoc again", &["Adds."]),
        ("\\code\n\\copydoc add\n\\endcode", &["\\copydoc add"]),
    ] {
        let members = vec![
            function(&["pkg", "add"], source),
            function(&["pkg", "again"], "\\copybrief add"),
            function(&["pkg", "f"], docs),
        ];
        let out = run("doxygen", members, PLACE_F).await;
        assert_eq!(warnings(&out), [""; 0], "{docs}");
        assert_eq!(lines(&out, "fk.pkg.f"), expected, "{docs}");
    }
}

/// The groups of the copied item are its own.
#[tokio::test]
async fn groups_are_not_copied() {
    let members = vec![
        function(&["pkg", "add"], "Adds.\n\\ingroup io"),
        function(&["pkg", "f"], "\\copydoc add"),
    ];
    let out = run("doxygen", members, "```{fk:auto-group} io\n```\n").await;
    assert_eq!(warnings(&out), [""; 0]);
    let text = format!("{:?}", out.documents[0].0);
    assert!(
        text.contains("fk.pkg.add") && !text.contains("fk.pkg.f\""),
        "{text}"
    );
}

/// A group the source puts an item in counts as one its comment names.
#[tokio::test]
async fn groups_of_the_source() {
    let mut f = function(&["pkg", "f"], "Runs.");
    f["groups"] = json!(["io"]);
    let out = run("plain", vec![f], "```{fk:auto-group} io\n```\n").await;
    assert_eq!(warnings(&out), [""; 0]);
    assert_eq!(lines(&out, "fk.pkg.f"), ["Runs."]);
}

#[tokio::test]
async fn jsdoc_copies() {
    let source = "Adds.\n\n@remarks Slowly.\n@param a - One.\n@param b - Two.\n@returns Sum.\n@example\nadd()\n@group io";
    for (docs, expected) in [
        (
            "{@inheritDoc add}",
            &[
                "Adds.",
                "Parameters",
                "a:",
                "One.",
                "b:",
                "Two.",
                "Returns",
                ":",
                "Sum.",
                "Remarks",
                "Slowly.",
            ][..],
        ),
        // What it says itself stands.
        (
            "{@inheritDoc pkg.add}\n\nMine.\n@param b - Other.\n@returns Mine.",
            &[
                "Adds.",
                "Mine.",
                "Parameters",
                "b:",
                "Other.",
                "a:",
                "One.",
                "Returns",
                ":",
                "Mine.",
                "Remarks",
                "Slowly.",
            ],
        ),
        (
            "The `{@inheritDoc add}` tag.",
            &["The {@inheritDoc add} tag."],
        ),
    ] {
        let members = vec![
            function(&["pkg", "add"], source),
            function(&["pkg", "f"], docs),
        ];
        let out = run("jsdoc", members, PLACE_F).await;
        assert_eq!(warnings(&out), [""; 0], "{docs}");
        assert_eq!(lines(&out, "fk.pkg.f"), expected, "{docs}");
    }
}

/// Without a name, a member's is that of the class its class extends.
#[tokio::test]
async fn members_inherit() {
    let place = "```{fk:auto-class} pkg.C\n```\n";
    for tag in ["{@inheritDoc}", "@inheritDoc", "@inheritdoc"] {
        let members = vec![
            class("A", &[], "An A.", &[("run", "Runs."), ("stop", "Stops.")]),
            class("B", &["A"], "A B.", &[("run", "")]),
            class(
                "C",
                &["B<T>", "Elsewhere"],
                tag,
                &[("run", tag), ("other", tag)],
            ),
        ];
        let out = run("jsdoc", members, place).await;
        // What a class from elsewhere says is not known.
        assert_eq!(warnings(&out), [""; 0], "{tag}");
        assert_eq!(lines(&out, "fk.pkg.C")[0], "A B.", "{tag}");
        assert_eq!(lines(&out, "fk.pkg.C.run"), ["Runs."], "{tag}");
        assert_eq!(lines(&out, "fk.pkg.C.other"), [""; 0], "{tag}");
    }
}

/// References in copied text are read where they were written.
#[tokio::test]
async fn references_are_copied() {
    let node = |target: &str| {
        json!({
            "node": {"kind": "role", "domain": "fk", "role": "obj", "target": target},
            "original": format!("{{@link {target}}}"),
        })
    };
    let mut a = class("A", &[], "", &[("run", ""), ("stop", "Stops.")]);
    a["members"][0]["docs"] = json!(format!("Not {}.", placeholder(0)));
    a["members"][0]["docs_nodes"] = json!([node("stop")]);
    let mut f = function(
        &["pkg", "f"],
        &format!("Like {}.\n\\copydoc {}", placeholder(0), placeholder(1)),
    );
    f["docs_nodes"] = json!([node("A"), node("A.run")]);
    let place = format!("{PLACE_F}\n```{{fk:auto-class}} pkg.A\n```\n");
    let out = run("doxygen", vec![a, f], &place).await;
    assert_eq!(warnings(&out), [""; 0]);
    assert_eq!(lines(&out, "fk.pkg.f"), ["Like A.", "Not stop."]);
    let found = format!(
        "{:?}",
        links(block(&out.documents[0].0, "fk.pkg.f").children())
    );
    assert!(found.contains("fk.pkg.A.stop"), "{found}");
}

/// So are mentions, which may also name what to copy.
#[tokio::test]
async fn mentions_are_copied() {
    let node = |target: &str| {
        json!({
            "node": {"kind": "mention", "domain": "fk", "target": target},
            "original": target,
        })
    };
    let mut a = class("A", &[], "", &[("run", ""), ("stop", "Stops.")]);
    a["members"][0]["docs"] = json!(format!(
        "Not {}, {} or {}.",
        placeholder(0),
        placeholder(1),
        placeholder(2)
    ));
    a["members"][0]["docs_nodes"] = json!([node("stop()"), node("halt()"), node("f()")]);
    let mut f = function(&["pkg", "f"], &format!("\\copydoc {}", placeholder(0)));
    f["docs_nodes"] = json!([node("A.run()")]);
    let place = format!("{PLACE_F}\n```{{fk:auto-class}} pkg.A\n```\n");
    let out = run("doxygen", vec![a, f], &place).await;
    assert_eq!(warnings(&out), [""; 0]);
    assert_eq!(lines(&out, "fk.pkg.f"), ["Not stop(), halt() or f()."]);
    assert_eq!(
        links(block(&out.documents[0].0, "fk.pkg.f").children()),
        ["stop() -> #fk.pkg.A.stop", "f() -> #fk.pkg.f"]
    );
    // What is on no page stays text.
    let mut a = class("A", &[], "", &[("run", ""), ("stop", "Stops.")]);
    a["members"][0]["docs"] = json!(format!("Not {}.", placeholder(0)));
    a["members"][0]["docs_nodes"] = json!([node("stop()")]);
    let mut f = function(&["pkg", "f"], &format!("\\copydoc {}", placeholder(0)));
    f["docs_nodes"] = json!([node("A.run()")]);
    let out = run("doxygen", vec![a, f], PLACE_F).await;
    assert_eq!(warnings(&out), [""; 0]);
    let f = block(&out.documents[0].0, "fk.pkg.f");
    assert!(
        !f.descendants()
            .any(|n| matches!(n, Node::PendingReference(_))),
        "{f:?}"
    );
    assert_eq!(lines(&out, "fk.pkg.f"), ["Not stop()."]);
}

#[tokio::test]
async fn copies_that_cannot_be_made() {
    let located = |name: &str, docs: &str| {
        let mut f = function(&["pkg", name], docs);
        f["docs_map"] = json!(lsdocs_apidoc::docs_map_of_lines(docs, &[40, 60]));
        f["location"] = json!({"file": "src/pkg.fk", "line": 1});
        f
    };
    let members = vec![
        located("f", "Mine.\n\\copydoc nothing"),
        function(&["pkg", "g"], "\\copydoc h"),
        function(&["pkg", "h"], "\\copydoc g"),
        json!({"kind": "function", "path": ["pkg", "_p"], "visibility": "private", "docs": "\\copydoc nothing"}),
    ];
    let out = run("doxygen", members, PLACE_F).await;
    assert_eq!(lines(&out, "fk.pkg.f"), ["Mine."]);
    let found = warnings(&out);
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(
        found[0],
        "`pkg.f`: no item `nothing` to copy the documentation of"
    );
    assert!(
        found[1].contains("copies its own documentation"),
        "{found:?}"
    );
    let d = &out.project_diagnostics[0];
    assert!(d.source.as_ref().unwrap().ends_with("src/pkg.fk"));
    assert_eq!(d.span.map(|s| (s.start, s.end)), Some((60, 76)));
    // In the file the comment is from.
    let mut f = located("f", "Mine.\n\\copydoc nothing");
    f["docs_file"] = json!("src/base.fk");
    let out = run("doxygen", vec![f], PLACE_F).await;
    let source = out.project_diagnostics[0].source.as_ref();
    assert!(source.unwrap().ends_with("src/base.fk"));
}

/// What a private item says may be copied, though it is not shown.
#[tokio::test]
async fn private_items_are_copied_from() {
    let members = vec![
        json!({"kind": "function", "path": ["pkg", "_p"], "visibility": "private", "docs": "Adds."}),
        function(&["pkg", "f"], "\\copydoc _p"),
    ];
    let out = run("doxygen", members, PLACE_F).await;
    assert_eq!(warnings(&out), [""; 0]);
    assert_eq!(lines(&out, "fk.pkg.f"), ["Adds."]);
}

/// Each way to write a tag: what is shown for it.
#[tokio::test]
async fn tags_as_they_are_written() {
    let method = |name: &str, docs: &str| json!({"kind": "method", "path": ["pkg", "V", name], "docs": docs});
    for (style, docs, expected) in [
        (
            "doxygen",
            "\\brief \\copybrief add\n\n\\details \\copydetails add",
            &["Adds.", "Slowly."][..],
        ),
        (
            "doxygen",
            "Like: \\copydoc V::go and more.",
            &["Like:", "Goes.", "and more."],
        ),
        (
            "doxygen",
            "The `\\copydoc add` command.",
            &["The \\copydoc add command."],
        ),
        ("doxygen", "\\copydoc V::operator()(int) const", &["Calls."]),
        ("doxygen", "\\copydoc V::operator bool", &["Is it."]),
        (
            "doxygen",
            "\\copydoc V::operator bool() const\nMine.",
            &["Is it.", "Mine."],
        ),
        ("doxygen", "\\copydoc V<int, T>::go(int)", &["Goes."]),
        ("doxygen", "Mine.\n\\copybrief only_params", &["Mine."]),
        // The struct of its own name.
        ("doxygen", "\\copydoc f", &["A struct."]),
        ("jsdoc", "{@inheritDoc V.(go:instance)}", &["Goes."]),
        ("jsdoc", "{@inheritDoc (V:class).go}", &["Goes."]),
        ("jsdoc", "{@inheritDoc @scope/lib#V.go}", &["Goes."]),
        ("jsdoc", "{@inheritDoc V#go}", &["Goes."]),
    ] {
        let members = vec![
            function(&["pkg", "add"], "Adds.\n\nSlowly."),
            function(&["pkg", "only_params"], "\\param a One."),
            json!({"kind": "class", "path": ["pkg", "V"], "docs": "A V.", "members": [
                method("go", "Goes."),
                method("operator()", "Calls."),
                method("operator bool", "Is it."),
            ]}),
            json!({"kind": "class", "path": ["pkg", "f"], "docs": "A struct."}),
            function(&["pkg", "f"], docs),
        ];
        let out = run(style, members, PLACE_F).await;
        assert_eq!(warnings(&out), [""; 0], "{docs}");
        assert_eq!(lines(&out, "fk.pkg.f-function"), expected, "{docs}");
    }
}

#[tokio::test]
async fn a_name_of_several_items() {
    let members = vec![
        class("A", &[], "", &[("run", "Runs.")]),
        class("B", &[], "", &[("run", "Runs too.")]),
        function(&["pkg", "f"], "\\copydoc run"),
    ];
    let out = run("doxygen", members, PLACE_F).await;
    assert_eq!(
        warnings(&out),
        ["`pkg.f`: several items are named `run`, so the documentation of none is copied"]
    );
}
