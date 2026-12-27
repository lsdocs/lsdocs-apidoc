//! Names that say what they are of: `+Counter.next` is a function in
//! `Counter`, `-Counter.next` a method.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::borrow::Cow;

use super::*;

/// [`Fake`], whose names may start with a sign.
#[derive(Clone, Copy)]
struct Signs;

impl Language for Signs {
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
    fn read_name<'n>(&self, name: &'n str) -> Cow<'n, str> {
        Cow::Borrowed(name.trim_start_matches(['+', '-']))
    }
    fn kinds_in_name(&self, name: &str) -> Vec<ItemKind> {
        match name.chars().next() {
            Some('+') => vec![ItemKind::Function],
            Some('-') => vec![ItemKind::Method, ItemKind::Property],
            _ => Vec::new(),
        }
    }
}

/// `Counter`, with a method and a function `next`, the method first, a
/// method `reset`, a property and a method `last`, a property `step`, and `f`, documented by `docs`.
fn items(docs: &str) -> Value {
    json!([
        {
            "kind": "class", "path": ["Counter"], "docs": "Counts.",
            "members": [
                {"kind": "method", "path": ["Counter", "next"], "docs": "Of one."},
                {"kind": "function", "path": ["Counter", "next"], "docs": "Of all."},
                {"kind": "method", "path": ["Counter", "reset"], "docs": "Starts over."},
                {"kind": "property", "path": ["Counter", "last"]},
                {"kind": "method", "path": ["Counter", "last"]},
                {"kind": "property", "path": ["Counter", "step"], "docs": "How far."},
            ],
        },
        {"kind": "function", "path": ["f"], "docs": docs},
    ])
}

const COUNTER: &str = "```{fk:auto-class} Counter\n```\n";

async fn page(md: &str, options: Value) -> TestRun {
    build_with(Signs, &[("a.md", md)], options).await
}

fn warnings(out: &TestRun) -> Vec<String> {
    out.project_diagnostics
        .iter()
        .chain(out.documents.iter().flat_map(|(_, d)| d))
        .map(|d| d.message.clone())
        .collect()
}

fn text(out: &TestRun) -> String {
    plain_text(&out.documents[0].0.children)
}

#[tokio::test]
async fn a_role_leads_to_what_the_name_says() {
    let md = format!(
        "{COUNTER}\n{{fk:obj}}`Counter.next` {{fk:obj}}`-Counter.next` {{fk:obj}}`+Counter.next` \
         {{fk:obj}}`+Counter.reset` {{fk:obj}}`Counter.last` {{fk:obj}}`-Counter.last` \
         {{fk:obj}}`-Counter.step`\n"
    );
    let out = page(&md, json!({"items": items("")})).await;
    assert_eq!(
        links(&out.documents[0].0.children),
        [
            "Counter.next -> #fk.Counter.next",
            "-Counter.next -> #fk.Counter.next",
            "+Counter.next -> #fk.Counter.next-function",
            "Counter.last -> #fk.Counter.last",
            // A method before a property, which is better than nothing.
            "-Counter.last -> #fk.Counter.last-method",
            "-Counter.step -> #fk.Counter.step",
        ]
    );
}

/// A property is found by a role of methods if the name may be of its getter.
#[tokio::test]
async fn a_role_takes_all_that_the_name_may_be_of() {
    let md = format!(
        "{COUNTER}\n{{fk:meth}}`-Counter.step` {{fk:meth}}`-Counter.last` \
         {{fk:attr}}`-Counter.step`\n"
    );
    let out = page(&md, json!({"items": items("")})).await;
    assert_eq!(warnings(&out), [""; 0]);
    assert_eq!(
        links(&out.documents[0].0.children),
        [
            "-Counter.step -> #fk.Counter.step",
            // The method still comes first.
            "-Counter.last() -> #fk.Counter.last-method",
            "-Counter.step -> #fk.Counter.step",
        ]
    );
    // One that does not say it, or says another kind, is as it was; and so
    // is a role that takes no methods.
    for (role, name) in [
        ("meth", "Counter.step"),
        ("meth", "+Counter.step"),
        ("class", "-Counter.step"),
    ] {
        let md = format!("{COUNTER}\n{{fk:{role}}}`{name}`\n");
        let out = page(&md, json!({"items": items("")})).await;
        let found = links(&out.documents[0].0.children);
        assert_eq!(found, [""; 0], "{role} {name}");
    }
}

#[tokio::test]
async fn an_auto_directive_places_what_the_name_says() {
    for (directive, shows, warning) in [
        ("function} +Counter.next", "Of all.", None),
        ("method} -Counter.next", "Of one.", None),
        ("property} -Counter.step", "How far.", None),
        (
            "method} +Counter.next",
            "",
            Some("fk:auto-method: \"+Counter.next\" is a function, not a method"),
        ),
        (
            "function} +Counter.reset",
            "",
            Some("fk:auto-function: no item named \"+Counter.reset\""),
        ),
    ] {
        let md = format!("```{{fk:auto-{directive}\n```\n");
        let out = page(&md, json!({"items": items("")})).await;
        assert_eq!(warnings(&out), Vec::from_iter(warning), "{directive}");
        let text = text(&out);
        assert!(text.contains(shows), "{directive}: {text}");
        let other = if shows == "Of all." {
            "Of one."
        } else {
            "Of all."
        };
        assert!(!text.contains(other), "{directive}: {text}");
    }
}

#[tokio::test]
async fn a_pattern_fits_what_it_says() {
    for (pattern, shows) in [
        ("+Counter.*", vec!["Of all."]),
        ("-Counter.*", vec!["Of one.", "Starts over."]),
        ("Counter.*", vec!["Of one.", "Of all.", "Starts over."]),
    ] {
        let options = json!({"items": items(""), "groups": {"g": [pattern]}});
        let out = page("```{fk:auto-group} g\n```\n", options).await;
        assert_eq!(warnings(&out), [""; 0], "{pattern}");
        let text = text(&out);
        let found: Vec<&str> = ["Of one.", "Of all.", "Starts over."]
            .into_iter()
            .filter(|docs| text.contains(docs))
            .collect();
        assert_eq!(found, shows, "{pattern}: {text}");
    }
    let options = json!({"items": items(""), "groups": {"g": ["+Counter.reset"]}});
    let out = page("Text.\n", options).await;
    assert_eq!(
        warnings(&out),
        ["groups: `g`: no item matches `+Counter.reset`"]
    );
}

#[tokio::test]
async fn what_the_name_says_is_excluded() {
    let options = |exclude: &str| {
        json!({
            "items": items(""),
            "pages": {"root": "api", "split": "item", "exclude": [exclude]},
        })
    };
    let of_f = |out: &TestRun| {
        let mut targets = link_targets(out).into_iter();
        targets
            .find(|(name, ..)| name == "f")
            .map(|(_, page, _)| page)
    };
    let out = page("Text.\n", options("+f")).await;
    assert_eq!(warnings(&out), [""; 0]);
    // What is in no module is on no other page.
    assert_eq!(of_f(&out), None);
    let out = page("Text.\n", options("-f")).await;
    assert!(of_f(&out).is_some());
    assert_eq!(warnings(&out), ["pages: `exclude`: no item matches `-f`"]);
}

#[tokio::test]
async fn a_copy_and_a_mention_take_what_the_name_says() {
    for (name, copied) in [("+Counter.next", "Of all."), ("-Counter.next", "Of one.")] {
        let options = json!({
            "items": items(&format!("\\copydoc {name}")), "doc_style": "doxygen",
        });
        let out = page("```{fk:auto-function} f\n```\n", options).await;
        assert_eq!(warnings(&out), [""; 0], "{name}");
        assert!(text(&out).contains(copied), "{name}: {}", text(&out));
    }
    let mut items = items(&format!("See {}.", lsdocs_apidoc::placeholder(0)));
    items[1]["docs_nodes"] = json!([{
        "node": {"kind": "mention", "domain": "fk", "target": "+Counter.next"},
        "original": "+Counter.next",
    }]);
    let md = format!("{COUNTER}\n```{{fk:auto-function}} f\n```\n");
    let out = page(&md, json!({"items": items})).await;
    assert_eq!(
        links(block(&out.documents[0].0, "fk.f").children()),
        ["+Counter.next -> #fk.Counter.next-function"]
    );
}

/// Another resolver would find the item by its name alone.
#[tokio::test]
async fn a_name_that_says_another_kind_is_no_open_reference() {
    let md = format!("{COUNTER}\nSee {{fk:obj}}`+Counter.reset`.\n");
    let out = page(&md, json!({"items": items("")})).await;
    let nodes = &out.documents[0].0.children;
    let is_open = |node: &Node| matches!(node, Node::PendingReference(_));
    assert!(!nodes.iter().flat_map(Node::descendants).any(is_open));
    assert!(text(&out).contains("See +Counter.reset"), "{}", text(&out));
    assert_eq!(warnings(&out), ["no target for `fk:obj` `+Counter.reset`"]);
    // One of no item here may be found elsewhere, and one of the kind it
    // says, which the role does not take, is found nowhere by it.
    for (role, name) in [("obj", "+Other.next"), ("class", "-Counter.next")] {
        let md = format!("{{fk:{role}}}`{name}`\n");
        let out = page(&md, json!({"items": items("")})).await;
        assert_eq!(pending(&out.documents[0].0).target, name[1..]);
        assert_eq!(warnings(&out), [""; 0]);
    }
}

/// [`Signs`], whose functions in classes are a construct of their own, and
/// where `+Counter.step` may be a property.
#[derive(Clone, Copy)]
struct Finer;

impl Language for Finer {
    fn domain(&self) -> &str {
        Signs.domain()
    }
    fn name(&self) -> &str {
        Signs.name()
    }
    fn code_language(&self) -> &str {
        Signs.code_language()
    }
    fn vocabulary(&self) -> Vocabulary {
        let mut vocabulary = Signs.vocabulary();
        vocabulary
            .constructs
            .push(Construct::new("static", ItemKind::Function, "static"));
        vocabulary.roles.push(RoleDecl::new("static", &["static"]));
        vocabulary
    }
    fn extract(&self, options: &Value, root: &Path, run: &Run) -> Result<Extracted, String> {
        Signs.extract(options, root, run)
    }
    fn read_name<'n>(&self, name: &'n str) -> Cow<'n, str> {
        Signs.read_name(name)
    }
    fn kinds_in_name(&self, name: &str) -> Vec<ItemKind> {
        match name.starts_with('+') {
            true => vec![ItemKind::Function, ItemKind::Property],
            false => Vec::new(),
        }
    }
}

/// It would not find the function in the class either.
#[tokio::test]
async fn a_role_of_other_functions_takes_no_property() {
    let md = format!("{COUNTER}\n{{fk:static}}`+Counter.step` {{fk:func}}`+Counter.step`\n");
    let out = build_with(Finer, &[("a.md", &md)], json!({"items": items("")})).await;
    assert_eq!(
        links(&out.documents[0].0.children),
        ["+Counter.step -> #fk.Counter.step"]
    );
}
