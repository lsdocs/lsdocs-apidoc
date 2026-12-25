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
