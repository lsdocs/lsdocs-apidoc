//! The tag styles.
#![allow(clippy::unwrap_used)]

use super::super::{DocStyle, Docs, Entry, Example, parse, parse_in, take_groups};

fn doxygen(text: &str) -> Docs {
    parse(text, DocStyle::Doxygen)
}

fn jsdoc(text: &str) -> Docs {
    parse(text, DocStyle::Jsdoc)
}

fn entry(name: Option<&str>, ty: Option<&str>, text: &str) -> Entry {
    Entry {
        name: name.map(str::to_owned),
        ty: ty.map(str::to_owned),
        text: text.to_owned(),
        ..Entry::default()
    }
}

fn section(title: &str, text: &str) -> (String, String) {
    (title.to_owned(), text.to_owned())
}

/// A heading ends a tag's text, and is body text itself.
#[test]
fn doxygen_sections_end_tags() {
    let docs = doxygen(
        "Adds.\n\\see sub(), mul\n\\section how How\nSo.\n\\note Slow.\n@subsection a B\n@paragraph c D",
    );
    assert_eq!(docs.see_also, ["sub()", "mul"]);
    assert_eq!(docs.sections, [("Note".to_owned(), "Slow.".to_owned())]);
    assert_eq!(
        docs.body,
        "Adds.\n\n\\section how How\nSo.\n\n@subsection a B\n\n@paragraph c D"
    );
}

#[test]
fn doxygen_tags() {
    for mark in ['\\', '@'] {
        let docs = |text: &str| doxygen(&text.replace('\\', &mark.to_string()));
        assert_eq!(
            docs("\\param x The x.").params,
            [entry(Some("x"), None, "The x.")]
        );
        assert_eq!(
            docs("\\tparam T Type.").type_params,
            [entry(Some("T"), None, "Type.")]
        );
        for name in ["return", "returns", "result"] {
            assert_eq!(
                docs(&format!("\\{name} The sum.")).returns,
                Some(entry(None, None, "The sum."))
            );
        }
        assert_eq!(
            docs("\\retval 0 Fine.\n\\retval -1 Not.").return_values,
            [
                entry(Some("0"), None, "Fine."),
                entry(Some("-1"), None, "Not.")
            ]
        );
        for name in ["throw", "throws", "exception"] {
            assert_eq!(
                docs(&format!("\\{name} E On x.")).raises,
                [entry(None, Some("E"), "On x.")]
            );
        }
        for name in ["brief", "short", "details"] {
            assert_eq!(docs(&format!("\\{name} Adds.")).body, "Adds.");
        }
        for (name, title) in [
            ("note", "Note"),
            ("warning", "Warning"),
            ("attention", "Attention"),
            ("remark", "Remark"),
            ("remarks", "Remarks"),
            ("pre", "Precondition"),
            ("post", "Postcondition"),
            ("invariant", "Invariant"),
            ("todo", "Todo"),
            ("bug", "Bug"),
            ("test", "Test"),
            ("author", "Author"),
            ("authors", "Authors"),
            ("version", "Version"),
            ("date", "Date"),
            ("copyright", "Copyright"),
        ] {
            assert_eq!(
                docs(&format!("\\{name} Text.")).sections,
                [section(title, "Text.")]
            );
        }
        assert_eq!(
            docs("\\par My title\nText.").sections,
            [section("My title", "Text.")]
        );
        assert_eq!(docs("\\since 1.2").since.as_deref(), Some("1.2"));
        assert_eq!(docs("\\deprecated No.").deprecated.as_deref(), Some("No."));
        assert_eq!(docs("\\see a\n\\sa b").see_also, ["a", "b"]);
    }
}

#[test]
fn jsdoc_tags() {
    for name in ["param", "arg", "argument"] {
        assert_eq!(
            jsdoc(&format!("@{name} {{string}} x - The x.")).params,
            [entry(Some("x"), Some("string"), "The x.")]
        );
    }
    for name in ["typeParam", "template"] {
        assert_eq!(
            jsdoc(&format!("@{name} T - Type.")).type_params,
            [entry(Some("T"), None, "Type.")]
        );
    }
    for name in ["property", "prop"] {
        assert_eq!(
            jsdoc(&format!("@{name} {{number}} a The a.")).attributes,
            [entry(Some("a"), Some("number"), "The a.")]
        );
    }
    for name in ["returns", "return"] {
        assert_eq!(
            jsdoc(&format!("@{name} {{Tree}} The tree.")).returns,
            Some(entry(None, Some("Tree"), "The tree."))
        );
    }
    for name in ["yields", "yield"] {
        assert_eq!(
            jsdoc(&format!("@{name} {{Tree}} Each.")).yields,
            Some(entry(None, Some("Tree"), "Each."))
        );
    }
    for name in ["throws", "exception"] {
        assert_eq!(
            jsdoc(&format!("@{name} {{E}} On x.")).raises,
            [entry(None, Some("E"), "On x.")]
        );
    }
    for name in [
        "description",
        "desc",
        "summary",
        "classdesc",
        "file",
        "fileoverview",
    ] {
        assert_eq!(jsdoc(&format!("@{name} Adds.")).body, "Adds.");
    }
    for (name, title) in [
        ("remarks", "Remarks"),
        ("todo", "Todo"),
        ("author", "Author"),
        ("version", "Version"),
        ("license", "License"),
        ("copyright", "Copyright"),
    ] {
        assert_eq!(
            jsdoc(&format!("@{name} Text.")).sections,
            [section(title, "Text.")]
        );
    }
    for name in ["defaultValue", "defaultvalue", "default"] {
        assert_eq!(
            jsdoc(&format!("@{name} `3`")).default.as_deref(),
            Some("`3`")
        );
        assert_eq!(jsdoc(&format!("@{name}")), Docs::default());
    }
    let docs = jsdoc("@since 1.2\n@deprecated No.\n@see a\n@see b");
    assert_eq!(docs.since.as_deref(), Some("1.2"));
    assert_eq!(docs.deprecated.as_deref(), Some("No."));
    assert_eq!(docs.see_also, ["a", "b"]);
    assert_eq!(jsdoc("@privateRemarks Secret.\n\nMore."), Docs::default());
}

/// Tags saying what an item is show nothing. The text after their line is
/// not theirs.
#[test]
fn jsdoc_modifiers() {
    for name in "public protected private internal package hidden ignore access alpha beta \
                 experimental readonly override virtual sealed abstract static async generator \
                 eventProperty decorator function func method class constructor interface enum \
                 namespace module packageDocumentation constant const member var type typedef \
                 callback name memberof exports global inner instance kind"
        .split_whitespace()
    {
        assert_eq!(jsdoc(&format!("@{name}")), Docs::default(), "{name}");
        assert_eq!(jsdoc(&format!("@{name} {{x}} y")), Docs::default());
    }
    assert_eq!(jsdoc("@internal\nAdds.").body, "Adds.");
    assert_eq!(jsdoc("@param x X.\n@async\n\nMore.").body, "More.");
    assert_eq!(jsdoc("@type {{\n  a: string,\n}}\nText.").body, "Text.");
}

#[test]
fn where_a_tags_text_ends() {
    let text = "@note a\nstill a\n\nb\n\n@version c";
    let docs = doxygen(text);
    assert_eq!(
        docs.sections,
        [section("Note", "a\nstill a"), section("Version", "c")]
    );
    assert_eq!(docs.body, "b");
    let docs = jsdoc("@remarks a\n\nb\n@version c");
    assert_eq!(
        docs.sections,
        [section("Remarks", "a\n\nb"), section("Version", "c")]
    );
    assert_eq!(docs.body, "");
}

#[test]
fn unknown_tags() {
    let docs = doxygen("\\param a A.\n\\foo x\n\nText.\n\\bar y");
    assert_eq!(docs.params, [entry(Some("a"), None, "A.\n\\foo x")]);
    assert_eq!(docs.body, "Text.\n\\bar y");
    let docs = jsdoc("@param a A.\n@foo x");
    assert_eq!(docs.params, [entry(Some("a"), None, "A.")]);
    assert_eq!(docs.sections, [section("foo", "x")]);
    assert_eq!(doxygen("@example a.cpp").body, "@example a.cpp");
}

#[test]
fn blank_lines_in_code_end_nothing() {
    for (open, close) in [
        ("```", "```"),
        ("~~~c", "~~~"),
        ("\\code{.c}", "\\endcode"),
        ("@code", "@endcode"),
        ("\\verbatim", "\\endverbatim"),
    ] {
        let code = format!("{open}\na\n\n@note b\n{close}");
        let docs = doxygen(&format!("\\param x X:\n{code}\nmore\n\nBody."));
        assert_eq!(
            docs.params,
            [entry(Some("x"), None, &format!("X:\n{code}\nmore"))]
        );
        assert_eq!(docs.body, "Body.");
        assert!(docs.sections.is_empty());
        // On the tag's own line.
        let docs = doxygen(&format!("\\return {code}\n\nBody."));
        assert_eq!(docs.returns.unwrap().text, code);
    }
    let docs = doxygen("\\note \\code a \\endcode\n\nBody.");
    assert_eq!(docs.body, "Body.");
}

#[test]
fn tags_in_code_are_text() {
    let fenced = "Text.\n\n```\n@param x\n@group y\n```";
    for style in [DocStyle::Doxygen, DocStyle::Jsdoc] {
        assert_eq!(parse(fenced, style).body, fenced);
        assert!(take_groups(fenced, style, true).1.is_empty());
    }
    let code = "Text.\n\n\\code\n@param x\n@group y\n\\endcode\n\n@group z";
    let (rest, names) = take_groups(code, DocStyle::Doxygen, true);
    assert_eq!(names, ["z"]);
    assert_eq!(doxygen(&rest).params, []);
    // `\code` is no markup in JSDoc.
    assert_eq!(take_groups(code, DocStyle::Jsdoc, true).1, ["y", "z"]);
}

/// In reStructuredText `~~~` underlines a heading.
#[test]
fn markup_without_fences() {
    let docs = parse_in(
        "Details\n~~~~~~~\n\nText.\n\n\\param x X.",
        DocStyle::Doxygen,
        false,
    );
    assert_eq!(docs.params, [entry(Some("x"), None, "X.")]);
}

#[test]
fn par_without_a_title() {
    let docs = doxygen("\\note a\n\\par\nb\n\nc\n\\par\nd");
    assert_eq!(docs.sections, [section("Note", "a\n\nb")]);
    assert_eq!(docs.body, "c\n\nd");
}

#[test]
fn examples() {
    let example = |title: Option<&str>, text: &str, code| Example {
        title: title.map(str::to_owned),
        text: text.to_owned(),
        code,
    };
    for (text, found) in [
        (
            "Adding\nDo:\n```ts\nf()\n```",
            example(Some("Adding"), "Do:\n```ts\nf()\n```", false),
        ),
        ("\n```ts\nf()\n```", example(None, "```ts\nf()\n```", false)),
        (
            "<caption>Adding</caption>\n```ts\nf()\n```",
            example(Some("Adding"), "```ts\nf()\n```", false),
        ),
        ("\n  f()\n\n    g()", example(None, "f()\n\n  g()", true)),
        ("f()\ng()", example(None, "f()\ng()", true)),
        (
            "<caption>Adding</caption>\nf()",
            example(Some("Adding"), "f()", true),
        ),
        ("```ts\nf()\n```", example(None, "```ts\nf()\n```", false)),
    ] {
        assert_eq!(jsdoc(&format!("@example {text}")).examples, [found]);
    }
    assert!(jsdoc("@example").examples.is_empty());
}

#[test]
fn parameters() {
    let direction = |text: &str| doxygen(&format!("\\param{text} buf The buffer.")).params;
    for (written, shown) in [
        ("[in]", "in"),
        ("[out]", "out"),
        ("[in,out]", "in, out"),
        ("[in, out]", "in, out"),
        (" [out,in]", "in, out"),
    ] {
        assert_eq!(
            direction(written),
            [Entry {
                direction: Some(shown.into()),
                ..entry(Some("buf"), None, "The buffer.")
            }]
        );
    }
    assert_eq!(
        doxygen("\\param a,b Both.").params,
        [entry(Some("a, b"), None, "Both.")]
    );
    let one = |text: &str| jsdoc(&format!("@param {text}")).params.remove(0);
    let optional = |e: Entry, default: Option<&str>| Entry {
        optional: true,
        default: default.map(str::to_owned),
        ..e
    };
    assert_eq!(
        one("[name] N."),
        optional(entry(Some("name"), None, "N."), None)
    );
    assert_eq!(
        one("{string} [name=a b] - N."),
        optional(entry(Some("name"), Some("string"), "N."), Some("a b"))
    );
    assert_eq!(
        one("[list=[1, 2]] N."),
        optional(entry(Some("list"), None, "N."), Some("[1, 2]"))
    );
    assert_eq!(
        one("{string=} name N."),
        optional(entry(Some("name"), Some("string"), "N."), None)
    );
    assert_eq!(
        one("{{a: string}} o O."),
        entry(Some("o"), Some("{a: string}"), "O.")
    );
    assert_eq!(one("x -\n  The x."), entry(Some("x"), None, "The x."));
    // Unclosed: as written.
    assert_eq!(one("{string x"), entry(Some("{string"), None, "x"));
}

#[test]
fn at_signs_that_are_no_tags() {
    let text = "Uses\n@angular/core and\nme@example.com\n@Injectable() too.\n{@link x} is.";
    assert_eq!(jsdoc(text).body, text);
}

#[test]
fn body_parts() {
    let docs = doxygen("\\brief A.\nmore\n\\param x X.\n\nB.\n\nC.\n\\note n\n\nD.");
    assert_eq!(docs.body, "A.\nmore\n\nB.\n\nC.\n\nD.");
    assert_eq!(docs.body_parts, ["A.\nmore", "B.\n\nC.", "D."]);
    // One part is the body.
    assert!(doxygen("A.\n\nB.").body_parts.is_empty());
}

#[test]
fn presets() {
    assert_eq!(DocStyle::Doxygen.dialect_preset(), Some("doxygen"));
    assert_eq!(DocStyle::Jsdoc.dialect_preset(), Some("jsdoc"));
    assert_eq!(DocStyle::Google.dialect_preset(), None);
    assert!(serde_json::from_str::<DocStyle>("\"tags\"").is_err());
}

#[test]
fn group_tags_after_a_tag_that_opens_code() {
    for (text, style, group) in [
        (
            "@example ```ts\nf();\n// @group no\n```\n@group things",
            DocStyle::Jsdoc,
            "things",
        ),
        (
            "\\note ```\n\\ingroup no\n```\n\\ingroup io",
            DocStyle::Doxygen,
            "io",
        ),
        (
            "\\note \\code\n\\ingroup no\n\\endcode\n\\ingroup io",
            DocStyle::Doxygen,
            "io",
        ),
    ] {
        assert_eq!(take_groups(text, style, true).1, [group], "{text}");
    }
}

#[test]
fn directions() {
    for (written, direction) in [
        ("[in]", "in"),
        ("[ out ]", "out"),
        ("[in, out]", "in, out"),
        ("[out,in]", "in, out"),
        ("[inout]", "in, out"),
        ("[in out]", "in, out"),
        ("[in/out]", "in, out"),
        ("[IN]", "in"),
    ] {
        let docs = doxygen(&format!("\\param{written} buf The buffer."));
        assert_eq!(
            docs.params[0].direction.as_deref(),
            Some(direction),
            "{written}"
        );
        assert_eq!(docs.params[0].name.as_deref(), Some("buf"));
        assert_eq!(docs.params[0].text, "The buffer.");
    }
}

#[test]
fn repeated_tags_keep_every_text() {
    let docs = doxygen(
        "\\return True.\n\\return False.\n\\deprecated Old.\n\\deprecated\n\\deprecated Slow.",
    );
    assert_eq!(docs.returns, Some(entry(None, None, "True.\n\nFalse.")));
    assert_eq!(docs.deprecated.as_deref(), Some("Old.\n\nSlow."));
    let docs = jsdoc("@returns {A} One.\n@returns {B} Two.\n@yields {C} x\n@yields {C}");
    assert_eq!(
        docs.returns,
        Some(entry(None, Some("A | B"), "One.\n\nTwo."))
    );
    assert_eq!(docs.yields, Some(entry(None, Some("C"), "x")));
}

#[test]
fn code_in_numbered_items() {
    let docs = doxygen("-# \\code\n   @param x in code\n   \\endcode\n-# b");
    assert!(docs.params.is_empty(), "{docs:?}");
    assert!(docs.body.ends_with("-# b"));
}

#[test]
fn several_type_parameters() {
    for (written, name, text) in [
        ("T, U", "T, U", ""),
        ("T,U The two.", "T, U", "The two."),
        ("T , U , V - The three.", "T, U, V", "The three."),
        ("T The, one.", "T", "The, one."),
    ] {
        let docs = jsdoc(&format!("@template {written}"));
        assert_eq!(
            docs.type_params,
            [entry(Some(name), None, text)],
            "{written}"
        );
    }
}

#[test]
fn a_titled_paragraph_may_start_after_a_blank_line() {
    let docs = doxygen("Runs.\n\\par Usage\n\n\\code\nrun\n\\endcode\n\nMore.");
    assert_eq!(docs.sections, [section("Usage", "\\code\nrun\n\\endcode")]);
    assert_eq!(docs.body, "Runs.\n\nMore.");
    // Another section's mark alone does not take what follows.
    let docs = doxygen("Runs.\n\\todo\n\nMore.");
    assert_eq!(docs.sections, [section("Todo", "")]);
    assert_eq!(docs.body, "Runs.\n\nMore.");
}

#[test]
fn related_items() {
    for (text, expected) in [
        ("a", &["a"][..]),
        (
            "a(), b::c(int, char), ~d",
            &["a()", "b::c(int, char)", "~d"],
        ),
        (
            "a, https://example.com/x,y.html, b",
            &["a", "https://example.com/x,y.html", "b"],
        ),
        (
            "operator==, V::operator()(int, int), operator<, operator[]",
            &[
                "operator==",
                "V::operator()(int, int)",
                "operator<",
                "operator[]",
            ],
        ),
        ("a.b.", &["a.b"]),
        // Text, not a list of names.
        ("a, b for details", &["a, b for details"]),
        (
            "[the docs](https://example.com)",
            &["[the docs](https://example.com)"],
        ),
        ("", &[]),
    ] {
        assert_eq!(
            doxygen(&format!("\\see {text}")).see_also,
            expected,
            "{text}"
        );
        assert_eq!(jsdoc(&format!("@see {text}")).see_also, expected, "{text}");
    }
}

#[test]
fn exceptions_without_a_type() {
    for style in [DocStyle::Doxygen, DocStyle::Jsdoc] {
        for (text, ty, rest) in [
            ("If it fails.", None, "If it fails."),
            ("when it fails.", None, "when it fails."),
            ("An error.", None, "An error."),
            ("Error If it fails.", Some("Error"), "If it fails."),
            ("std::bad_alloc", Some("std::bad_alloc"), ""),
            ("Oops when it fails.", Some("Oops"), "when it fails."),
        ] {
            assert_eq!(
                parse(&format!("@throws {text}"), style).raises,
                [entry(None, ty, rest)],
                "{text}"
            );
        }
    }
}

#[test]
fn a_hyphen_before_the_text_is_no_list() {
    for style in [DocStyle::Doxygen, DocStyle::Jsdoc] {
        let docs = parse(
            "@returns - The sum.\n@todo - Later,\nmaybe.\n@deprecated - Old.",
            style,
        );
        assert_eq!(docs.returns, Some(entry(None, None, "The sum.")));
        assert_eq!(docs.sections, [section("Todo", "Later,\nmaybe.")]);
        assert_eq!(docs.deprecated.as_deref(), Some("Old."));
        // A list is.
        let docs = parse("@returns - One.\n- Two.\n@todo\n- One.", style);
        assert_eq!(docs.returns, Some(entry(None, None, "- One.\n- Two.")));
        assert_eq!(docs.sections, [section("Todo", "- One.")]);
    }
    let docs = jsdoc("@returns {number} - The sum.");
    assert_eq!(docs.returns, Some(entry(None, Some("number"), "The sum.")));
}

#[test]
fn versions_and_joint_parameters() {
    assert_eq!(
        doxygen("\\since 1.0\n\\since 2.0 (Windows)")
            .since
            .as_deref(),
        Some("1.0, 2.0 (Windows)")
    );
    assert_eq!(
        doxygen("\\param[in] a,b Both.\n\\param c, the last.").params,
        [
            Entry {
                direction: Some("in".into()),
                ..entry(Some("a, b"), None, "Both.")
            },
            entry(Some("c"), None, "the last."),
        ]
    );
}

#[test]
fn a_decorator_in_an_example_is_code() {
    let docs = jsdoc("@example\n@Injectable\nclass A {}\n@returns A.");
    assert_eq!(docs.examples[0].text, "@Injectable\nclass A {}");
    assert!(docs.sections.is_empty());
    assert_eq!(docs.returns, Some(entry(None, None, "A.")));
}

#[test]
fn a_list_after_a_type_keeps_its_items() {
    let docs = jsdoc("@returns {Object}\n- `a`: One.\n- `b`: Two.\n@throws {E}\n- One.");
    assert_eq!(
        docs.returns,
        Some(entry(None, Some("Object"), "- `a`: One.\n- `b`: Two."))
    );
    assert_eq!(docs.raises, [entry(None, Some("E"), "- One.")]);
}

#[test]
fn an_empty_version_says_nothing() {
    assert_eq!(
        jsdoc("@since\n@since 1.0\n@since").since.as_deref(),
        Some("1.0")
    );
    assert_eq!(jsdoc("@since").since, None);
}

#[test]
fn names_and_their_parameters() {
    use super::super::{is_name, without_parameters};
    for (name, without) in [
        ("f(int, char)", "f"),
        ("f()", "f"),
        ("operator()", "operator()"),
        ("V::operator()(int)", "V::operator()"),
        ("operator==(V, V)", "operator=="),
        ("my_operator(int)", "my_operator"),
        ("operators", "operators"),
    ] {
        assert!(is_name(name), "{name}");
        assert_eq!(without_parameters(name), without);
    }
    for text in ["", "a b", "a+b", "`a`", "operator", "https://a.b", "(a)"] {
        assert_eq!(is_name(text), text == "operator", "{text}");
    }
}

/// The other styles' "see also" holds URLs and lists too.
#[test]
fn related_items_of_other_styles() {
    let docs = parse(
        "Runs.\n\nSee Also:\n    a, https://example.com/x\n",
        DocStyle::Google,
    );
    assert_eq!(docs.see_also, ["a", "https://example.com/x"]);
    // A `:` ends a name only before its description.
    for (written, names) in [
        ("a.b: Says.", &["a.b"][..]),
        ("a : Says.", &["a"]),
        ("A:b, c::d: Says.", &["A:b", "c::d"]),
        ("a:", &["a"]),
    ] {
        let docs = parse(
            &format!("Runs.\n\nSee Also:\n    {written}\n"),
            DocStyle::Google,
        );
        assert_eq!(docs.see_also, names, "{written}");
    }
    let docs = parse(":seealso: a, b", DocStyle::Sphinx);
    assert_eq!(docs.see_also, ["a", "b"]);
}
