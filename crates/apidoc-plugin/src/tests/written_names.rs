//! Names as a language writes them, when that is not how its paths are
//! joined: `Square:scale` for the method `scale` of `Square`.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::borrow::Cow;

use lsdocs_plugin_sdk::doctree::PendingReference;

use super::*;

/// [`Fake`], with methods written after a `:`.
#[derive(Clone, Copy)]
struct Colons;

impl Language for Colons {
    fn domain(&self) -> &str {
        Fake.domain()
    }
    fn name(&self) -> &str {
        Fake.name()
    }
    fn code_language(&self) -> &str {
        Fake.code_language()
    }
    fn reexports_are_names(&self) -> bool {
        true
    }
    fn vocabulary(&self) -> Vocabulary {
        Fake.vocabulary()
    }
    fn extract(&self, options: &Value, root: &Path, run: &Run) -> Result<Extracted, String> {
        Fake.extract(options, root, run)
    }
    fn read_name<'n>(&self, name: &'n str) -> Cow<'n, str> {
        match name.contains(':') && !name.contains("::") {
            true => Cow::Owned(name.replace(':', ".")),
            false => Cow::Borrowed(name),
        }
    }
}

/// `shapes`, with the method `scale` of `Square` and the function `twice`,
/// documented by `twice`.
fn shapes(twice: &str) -> Value {
    json!([{
        "kind": "module", "path": ["shapes"],
        "members": [
            {
                "kind": "class", "path": ["shapes", "Square"], "docs": "Has corners.",
                "members": [{
                    "kind": "method", "path": ["shapes", "Square", "scale"], "docs": "Grows it.",
                }],
            },
            {"kind": "function", "path": ["shapes", "twice"], "docs": twice},
        ],
    }])
}

const SQUARE: &str = "```{fk:auto-class} shapes.Square\n```\n";

async fn page<L: Language + Copy>(language: L, md: &str, options: Value) -> TestRun {
    build_with(language, &[("a.md", md)], options).await
}

fn warnings(out: &TestRun) -> Vec<String> {
    out.project_diagnostics
        .iter()
        .chain(out.documents.iter().flat_map(|(_, d)| d))
        .map(|d| d.message.clone())
        .collect()
}

fn pending(doc: &Document) -> Vec<&PendingReference> {
    doc.descendants()
        .filter_map(|n| match n {
            Node::PendingReference(p) => Some(p),
            _ => None,
        })
        .collect()
}

/// The paths of the blocks shown, in order.
fn shown(out: &TestRun) -> Vec<String> {
    out.documents[0]
        .0
        .descendants()
        .filter_map(|n| match n {
            Node::Custom(c) if c.kind == "api-item" => {
                let path = c.attrs.get("scope").cloned().unwrap();
                Some(
                    serde_json::from_value::<Vec<String>>(path)
                        .unwrap()
                        .join("."),
                )
            }
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn a_role_shows_the_name_as_written() {
    let md = format!(
        "{SQUARE}\n{{fk:obj}}`shapes.Square:scale` {{fk:meth}}`~shapes.Square:scale` \
         {{fk:meth}}`growing <shapes.Square:scale>`\n"
    );
    let out = page(Colons, &md, json!({"items": shapes("")})).await;
    assert_eq!(warnings(&out), [""; 0]);
    assert_eq!(
        links(&out.documents[0].0.children),
        [
            "shapes.Square:scale -> #fk.shapes.Square.scale",
            "scale() -> #fk.shapes.Square.scale",
            "growing -> #fk.shapes.Square.scale",
        ]
    );
}

/// What other resolvers look for is the name in the index's form.
#[tokio::test]
async fn a_missing_target_is_left_as_its_path() {
    let md = "{fk:obj}`Round:scale` {fk:obj}`~Round:scale`\n";
    let out = page(Colons, md, json!({"items": shapes("")})).await;
    let doc = &out.documents[0].0;
    let left: Vec<_> = pending(doc)
        .iter()
        .map(|p| (p.target.as_str(), plain_text(&p.children)))
        .collect();
    assert_eq!(
        left,
        [
            ("Round.scale", "Round:scale".to_owned()),
            ("Round.scale", "scale".to_owned())
        ]
    );
}

#[tokio::test]
async fn an_auto_directive_takes_the_written_name() {
    let md = "```{fk:auto-method} shapes.Square:scale\n```\n\n\
              ```{fk:current-module} shapes\n```\n\n\
              ```{fk:auto-method} Square:scale\n:no-members:\n```\n";
    let out = page(Colons, md, json!({"items": shapes("")})).await;
    assert_eq!(shown(&out), ["shapes.Square.scale", "shapes.Square.scale"]);
}

/// A warning has the name as the page has it.
#[tokio::test]
async fn an_auto_directive_without_an_item() {
    let md = "```{fk:auto-method} Round:scale\n```\n";
    let out = page(Colons, md, json!({"items": shapes("")})).await;
    assert_eq!(
        warnings(&out),
        ["fk:auto-method: no item named \"Round:scale\""]
    );
}

#[tokio::test]
async fn a_description_has_the_written_name() {
    for (directive, id, signature) in [
        (
            "{fk:method} Circle:grow(by: number, to: a:b): Circle",
            "fk.Circle.grow",
            "grow(by: number, to: a:b) -> Circle",
        ),
        ("{fk:method} Circle:grow", "fk.Circle.grow", "grow()"),
        // The `:` before a type ends the name.
        (
            "{fk:attribute} Circle.side: number",
            "fk.Circle.side",
            "side: number",
        ),
        (
            "{fk:attribute} Circle.side:number",
            "fk.Circle.side",
            "side: number",
        ),
    ] {
        let md = format!("```{directive}\nSays.\n```\n");
        let out = page(Colons, &md, json!({"items": []})).await;
        assert_eq!(warnings(&out), [""; 0], "{directive}");
        let block = find(&out.documents[0].0, id);
        assert!(matches!(block, Node::ObjectTarget(_)), "{directive}");
        let codes: Vec<_> = out.documents[0].0.children.iter().flat_map(codes).collect();
        assert_eq!(codes, [signature], "{directive}");
    }
}

/// The `:module:` option and the scope directives.
#[tokio::test]
async fn a_scope_takes_the_written_name() {
    for md in [
        "```{fk:function} f()\n:module: a:b\n```\n",
        "```{fk:current-module} a:b\n```\n\n```{fk:function} f()\n```\n",
        "```{fk:module} a:b\n```\n\n```{fk:function} f()\n```\n",
    ] {
        let out = page(Colons, md, json!({"items": []})).await;
        find(&out.documents[0].0, "fk.a.b.f");
        assert!(
            link_targets(&out)
                .iter()
                .any(|(name, _, _)| name == "a.b.f"),
            "{md}"
        );
    }
}

#[tokio::test]
async fn a_copy_takes_the_written_name() {
    for (style, tag) in [
        ("jsdoc", "{@inheritDoc Square:scale}"),
        ("doxygen", "\\copydoc Square:scale"),
    ] {
        let out = page(
            Colons,
            "```{fk:auto-function} shapes.twice\n```\n",
            json!({"items": shapes(tag), "doc_style": style}),
        )
        .await;
        assert_eq!(warnings(&out), [""; 0], "{style}");
        let text = plain_text(&out.documents[0].0.children);
        assert!(text.contains("Grows it."), "{style}: {text}");
    }
}

#[tokio::test]
async fn patterns_take_the_written_name() {
    let out = page(
        Colons,
        "```{fk:auto-group} g\n```\n",
        json!({"items": shapes(""), "groups": {"g": ["shapes.Square:*"]}}),
    )
    .await;
    assert_eq!(warnings(&out), [""; 0]);
    assert_eq!(shown(&out), ["shapes.Square.scale"]);
}

/// As in references, `::` separates names too, unless it is part of one.
#[tokio::test]
async fn patterns_take_two_colons() {
    let mut items = shapes("");
    let square = &mut items[0]["members"][0]["members"];
    let odd = json!({"kind": "method", "path": ["shapes", "Square", "a::b"]});
    square.as_array_mut().unwrap().push(odd);
    let (scale, odd) = ("shapes.Square.scale", "shapes.Square.a::b");
    for (pattern, fits) in [
        ("shapes::Square::scale", vec![scale]),
        (" shapes.Square::scale ", vec![scale]),
        ("shapes::Square::*", vec![scale, odd]),
        ("shapes.Square.a::b", vec![odd]),
        ("**a::b", vec![odd]),
    ] {
        let options = json!({"items": items, "groups": {"g": [pattern]}});
        let out = page(Fake, "```{fk:auto-group} g\n```\n", options).await;
        assert_eq!(warnings(&out), [""; 0], "{pattern}");
        assert_eq!(shown(&out), fits, "{pattern}");
    }
}

/// What a pattern with a written name fits has no page of its own.
#[tokio::test]
async fn excluded_by_the_written_name() {
    let place = async |exclude: Value| {
        let options = json!({
            "items": shapes("Doubles."),
            "pages": {"root": "api", "split": "item", "exclude": exclude},
        });
        let out = page(Colons, "Text.\n", options).await;
        assert_eq!(warnings(&out), [""; 0]);
        let twice = |t: &(String, String, String)| t.0 == "shapes.twice";
        link_targets(&out).into_iter().find(twice).unwrap().1
    };
    let own = place(json!([])).await;
    let excluded = place(json!(["shapes.twice"])).await;
    assert_ne!(own, excluded);
    assert_eq!(place(json!(["shapes:twice"])).await, excluded);
}

/// Without a form of its own, a name is read as before.
#[tokio::test]
async fn other_languages_keep_the_colon() {
    let md = format!("{SQUARE}\n{{fk:obj}}`shapes.Square:scale`\n");
    let out = page(Fake, &md, json!({"items": shapes("")})).await;
    let left: Vec<_> = pending(&out.documents[0].0)
        .iter()
        .map(|p| p.target.clone())
        .collect();
    assert_eq!(left, ["shapes.Square:scale"]);
}

/// What a comment may refer to is found by the written name, and shown so.
#[tokio::test]
async fn a_mention_takes_the_written_name() {
    let mut items = shapes(&format!("See {}.", lsdocs_apidoc::placeholder(0)));
    items[0]["members"][1]["docs_nodes"] = json!([{
        "node": {"kind": "mention", "domain": "fk", "target": "Square:scale()"},
        "original": "Square:scale()",
    }]);
    let md = format!("{SQUARE}\n```{{fk:auto-function}} shapes.twice\n```\n");
    let out = page(Colons, &md, json!({"items": items})).await;
    let twice = block(&out.documents[0].0, "fk.shapes.twice");
    assert_eq!(
        links(twice.children()),
        ["Square:scale() -> #fk.shapes.Square.scale"]
    );
}

#[tokio::test]
async fn a_missing_target_has_no_empty_part() {
    let out = page(Colons, "{fk:obj}`:nope`\n", json!({"items": []})).await;
    assert_eq!(pending(&out.documents[0].0)[0].target, "nope");
}

#[tokio::test]
async fn warnings_have_the_written_name() {
    let mut items = shapes("");
    let mut other = items[0].clone();
    other["path"] = json!(["round"]);
    other["members"] = json!([{
        "kind": "class", "path": ["round", "Square"],
        "members": [{"kind": "method", "path": ["round", "Square", "scale"]}],
    }]);
    items.as_array_mut().unwrap().push(other);
    let md =
        format!("{SQUARE}\n```{{fk:auto-class}} round.Square\n```\n\n{{fk:obj}}`Square:scale`\n");
    let out = page(Colons, &md, json!({"items": items})).await;
    let found = warnings(&out);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("more than one target for \"Square:scale\": "),
        "{found:?}"
    );
    let problem = super::super::read_pattern(&Colons, "a:***").unwrap_err();
    assert_eq!(problem, "`a:***`: more than two `*` in a row");
}

/// Two languages that fall back to each other: `aa`, which writes `:`, and
/// `bb`, which does not.
#[derive(Clone, Copy)]
enum Pair {
    Aa,
    Bb,
}

impl Language for Pair {
    fn domain(&self) -> &str {
        match self {
            Pair::Aa => "aa",
            Pair::Bb => "bb",
        }
    }
    fn name(&self) -> &str {
        self.domain()
    }
    fn code_language(&self) -> &str {
        "text"
    }
    fn vocabulary(&self) -> Vocabulary {
        let other = match self {
            Pair::Aa => "bb",
            Pair::Bb => "aa",
        };
        Vocabulary {
            fallback: vec![other.into()],
            ..Fake.vocabulary()
        }
    }
    fn extract(&self, options: &Value, root: &Path, run: &Run) -> Result<Extracted, String> {
        Fake.extract(options, root, run)
    }
    fn read_name<'n>(&self, name: &'n str) -> Cow<'n, str> {
        match self {
            Pair::Aa => Colons.read_name(name),
            Pair::Bb => Cow::Borrowed(name),
        }
    }
}

struct Both;

impl Family for Both {
    type Language = Pair;
    fn name(&self) -> &str {
        "both"
    }
    fn languages(&self) -> &[Pair] {
        &[Pair::Aa, Pair::Bb]
    }
    fn extract(&self, options: &Value, root: &Path, run: &Run) -> Result<Extracted, String> {
        Fake.extract(options, root, run)
    }
}

/// A name is in the language of the comment it is in, wherever it leads.
#[tokio::test]
async fn a_copy_reads_the_name_as_its_own_language() {
    for (from, to, copied) in [("aa", "bb", true), ("bb", "aa", false)] {
        let items = json!([
            {"kind": "module", "path": ["m"], "domain": from, "members": [
                {"kind": "function", "path": ["m", "f"], "docs": "{@inheritDoc Square:scale}"},
            ]},
            {"kind": "class", "path": ["Square"], "domain": to, "members": [
                {"kind": "method", "path": ["Square", "scale"], "docs": "Grows it."},
            ]},
        ]);
        let md = format!("```{{{from}:auto-function}} m.f\n```\n");
        let out = build_plugin(
            family(Both, "0.0.0"),
            &family_syntax(&Both, None),
            &[("a.md", &md)],
            json!({"items": items, "doc_style": "jsdoc"}),
        )
        .await;
        let text = plain_text(&out.documents[0].0.children);
        assert_eq!(text.contains("Grows it."), copied, "{from}: {text}");
        assert_eq!(warnings(&out).is_empty(), copied, "{from}");
    }
}

/// A page that describes `inner`, a member, inside the class `Square`.
fn inside_square(inner: &str) -> String {
    format!(":::{{fk:class}} shapes.Square\n```{{fk:{inner}\n```\n:::\n")
}

/// The name of the class may be repeated in it, as Sphinx has it.
#[tokio::test]
async fn a_member_described_in_its_class_may_name_the_class() {
    for inner in [
        "method} scale(by)",
        "method} Square:scale(by)",
        "method} Square.scale(by)",
        "method} shapes.Square:scale(by)",
    ] {
        let out = page(Colons, &inside_square(inner), json!({"items": []})).await;
        assert_eq!(warnings(&out), [""; 0], "{inner}");
        assert_eq!(
            shown(&out),
            ["shapes.Square", "shapes.Square.scale"],
            "{inner}"
        );
        let targets: Vec<String> = super::link_targets(&out)
            .into_iter()
            .map(|(name, ..)| name)
            .collect();
        assert_eq!(targets, ["shapes.Square", "shapes.Square.scale"], "{inner}");
    }
}

/// One of the class's own name is in it, and so is what only starts alike.
#[tokio::test]
async fn a_member_named_as_its_class_is_in_it() {
    for (inner, path) in [
        ("method} Square(by)", "shapes.Square.Square"),
        ("method} Square.Square(by)", "shapes.Square.Square"),
        ("method} Squares.scale(by)", "shapes.Square.Squares.scale"),
        ("method} shapes.scale(by)", "shapes.Square.shapes.scale"),
    ] {
        let out = page(Fake, &inside_square(inner), json!({"items": []})).await;
        assert_eq!(shown(&out), ["shapes.Square", path], "{inner}");
    }
}

/// A scope set for what follows is not what a name is written in.
#[tokio::test]
async fn a_name_after_a_scope_is_in_it() {
    let md = "```{fk:current-module} shapes\n```\n\n```{fk:function} shapes.twice(x)\n```\n";
    let out = page(Fake, md, json!({"items": []})).await;
    assert_eq!(shown(&out), ["shapes.shapes.twice"]);

    let md = ":::{fk:class} shapes.Square\n```{fk:current-module} shapes\n```\n\n\
              ```{fk:function} Square.Square.f(x)\n```\n:::\n";
    let out = page(Fake, md, json!({"items": []})).await;
    assert_eq!(shown(&out), ["shapes.Square", "shapes.Square.Square.f"]);
}
