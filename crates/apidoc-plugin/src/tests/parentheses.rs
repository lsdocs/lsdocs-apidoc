//! Which links show `()` after the name.

#![allow(clippy::unwrap_used, clippy::panic)]

use super::*;

/// [`Fake`], with parentheses after the names of functions in modules only.
#[derive(Clone, Copy)]
struct Bare;

impl Language for Bare {
    fn domain(&self) -> &str {
        Fake.domain()
    }
    fn name(&self) -> &str {
        Fake.name()
    }
    fn code_language(&self) -> &str {
        Fake.code_language()
    }
    fn vocabulary(&self) -> Vocabulary {
        Fake.vocabulary()
    }
    fn extract(&self, options: &Value, root: &Path, run: &Run) -> Result<Extracted, String> {
        Fake.extract(options, root, run)
    }
    fn shows_parentheses(&self, _kind: &ItemKind, path: &[String]) -> bool {
        path.len() < 3
    }
}

/// Two languages: `aa`, whose links show none, falls back to `bb`.
#[derive(Clone, Copy)]
enum Two {
    Aa,
    Bb,
}

impl Language for Two {
    fn domain(&self) -> &str {
        match self {
            Two::Aa => "aa",
            Two::Bb => "bb",
        }
    }
    fn name(&self) -> &str {
        self.domain()
    }
    fn code_language(&self) -> &str {
        "text"
    }
    fn vocabulary(&self) -> Vocabulary {
        Vocabulary {
            fallback: match self {
                Two::Aa => vec!["bb".into()],
                Two::Bb => Vec::new(),
            },
            ..Fake.vocabulary()
        }
    }
    fn extract(&self, options: &Value, root: &Path, run: &Run) -> Result<Extracted, String> {
        Fake.extract(options, root, run)
    }
    fn shows_parentheses(&self, _kind: &ItemKind, _path: &[String]) -> bool {
        matches!(self, Two::Bb)
    }
}

struct Both;

impl Family for Both {
    type Language = Two;
    fn name(&self) -> &str {
        "both"
    }
    fn languages(&self) -> &[Two] {
        &[Two::Aa, Two::Bb]
    }
    fn extract(&self, options: &Value, root: &Path, run: &Run) -> Result<Extracted, String> {
        Fake.extract(options, root, run)
    }
}

const PAGE: &str = "```{fk:auto-module} m\n:with-summary:\n```\n\n\
    ```{fk:auto-class} m.C\n:with-summary:\n```\n\n\
    {fk:func}`m.f` {fk:meth}`m.C.go` {fk:meth}`~m.C.go` {fk:meth}`m.D.go` {fk:func}`m.g`\n";

/// The texts of the links and open references of [`PAGE`], and of the code
/// in its tables.
async fn names<L: Language + Copy>(language: L) -> (Vec<String>, Vec<String>) {
    let items = json!([{"kind": "module", "path": ["m"], "members": [
        {"kind": "function", "path": ["m", "f"]},
        {"kind": "class", "path": ["m", "C"], "members": [
            {"kind": "method", "path": ["m", "C", "go"]},
        ]},
    ]}]);
    let out = build_with(language, &[("a.md", PAGE)], json!({"items": items})).await;
    let nodes = &out.documents[0].0.children;
    let text = |node: &Node| match node {
        Node::Link(link) => Some(plain_text(&link.children)),
        Node::PendingReference(open) => Some(plain_text(&open.children)),
        _ => None,
    };
    let (tables, others): (Vec<&Node>, Vec<&Node>) = nodes
        .iter()
        .flat_map(Node::descendants)
        .filter(|n| matches!(n, Node::Table(_) | Node::Paragraph(_)))
        .partition(|n| matches!(n, Node::Table(_)));
    let in_tables = tables
        .iter()
        .flat_map(|t| t.descendants())
        .filter_map(text)
        .collect();
    let last = others.last().unwrap();
    (last.descendants().filter_map(text).collect(), in_tables)
}

#[tokio::test]
async fn a_language_says_which_links_show_parentheses() {
    let (links, tables) = names(Fake).await;
    assert_eq!(links, ["m.f()", "m.C.go()", "go()", "m.D.go()", "m.g()"]);
    assert!(tables.contains(&"go()".to_owned()), "{tables:?}");

    let (links, tables) = names(Bare).await;
    assert_eq!(links, ["m.f()", "m.C.go", "go", "m.D.go", "m.g()"]);
    assert!(tables.contains(&"f()".to_owned()), "{tables:?}");
    assert!(tables.contains(&"go".to_owned()), "{tables:?}");
    assert!(!tables.contains(&"go()".to_owned()), "{tables:?}");
}

/// An item of another language has the parentheses that has, whatever the
/// language of the role.
#[tokio::test]
async fn a_fallback_domain_shows_its_own_parentheses() {
    let items = json!([
        {"kind": "function", "path": ["f"], "domain": "aa"},
        {"kind": "function", "path": ["g"], "domain": "bb"},
    ]);
    let md = "```{aa:auto-function} f\n```\n\n```{bb:auto-function} g\n```\n\n\
              {aa:func}`f` {aa:func}`g` {bb:func}`g`\n";
    let out = build_plugin(
        family(Both, "0.0.0"),
        &family_syntax(&Both, None),
        &[("a.md", md)],
        json!({"items": items}),
    )
    .await;
    assert_eq!(
        links(&out.documents[0].0.children),
        ["f -> #aa.f", "g() -> #bb.g", "g() -> #bb.g"]
    );
}
