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
    fn shows_parentheses(&self, kind: &ItemKind, path: &[String]) -> bool {
        kind.links_with_parentheses() && path.len() < 3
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
