//! The types in signatures lead to where they are documented.

use lsdocs_plugin_sdk::doctree::{CodeBlock, PendingReference};

use super::*;

/// A function `path` with the signature `text`, in which each `(written,
/// target)` is a link, in order.
fn function(path: &[&str], text: &str, links: &[(&str, &[&str])]) -> Value {
    let mut from = 0;
    let links: Vec<Value> = links
        .iter()
        .map(|(written, target)| {
            let start = from + text[from..].find(written).unwrap();
            from = start + written.len();
            json!({"at": [start, from], "target": target, "role": "type"})
        })
        .collect();
    json!({
        "kind": "function", "path": path, "docs": "Says.",
        "signature": {"text": text, "links": links}
    })
}

fn class(path: &[&str]) -> Value {
    json!({"kind": "class", "path": path, "signature": {"text": "class"}})
}

async fn page(source: &str, items: Value, names: &[&str]) -> Document {
    let shown = |name: &&str| {
        let kind = match name.starts_with(char::is_lowercase) {
            true => "function",
            false => "class",
        };
        format!("```{{fk:auto-{kind}}} {name}\n```\n")
    };
    let text: Vec<String> = names.iter().map(shown).collect();
    let out = build(&[(source, &text.join("\n"))], json!({"items": items})).await;
    let (doc, diagnostics) = out.into_iter().next().unwrap();
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    doc
}

/// The signature with `value`.
fn signature<'a>(doc: &'a Document, value: &str) -> &'a CodeBlock {
    doc.descendants()
        .find_map(|n| match n {
            Node::CodeBlock(b) if b.value == value => Some(b),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no signature {value:?} in {doc:#?}"))
}

#[tokio::test]
async fn documented_types_are_links() {
    let text = "Id make(Other o)";
    let items = json!([
        function(
            &["make"],
            text,
            &[("Id", &["Id"]), ("Other", &["ext", "Other"])]
        ),
        class(&["Id"]),
    ]);
    let doc = page("a.md", items, &["make", "Id"]).await;
    let block = signature(&doc, text);
    assert_eq!(links(&block.children), ["Id -> #fk.Id"]);
    assert_eq!(plain_text(&block.children), text);
    // One documented elsewhere, if anywhere, is left for other plugins.
    let pending: Vec<&PendingReference> = block
        .children
        .iter()
        .filter_map(|n| match n {
            Node::PendingReference(r) => Some(r),
            _ => None,
        })
        .collect();
    let [other] = pending[..] else {
        panic!("{pending:?}")
    };
    assert_eq!(
        (&*other.domain, &*other.role, &*other.target),
        ("fk", "type", "ext.Other")
    );
    assert!(other.optional && other.explicit);
    assert_eq!(plain_text(&other.children), "Other");
}

#[tokio::test]
async fn signatures_without_links_are_plain() {
    let items = json!([function(&["make"], "int make()", &[])]);
    let doc = page("a.md", items, &["make"]).await;
    assert_eq!(signature(&doc, "int make()").children, []);
}

#[tokio::test]
async fn overloads_keep_their_own_links() {
    let mut make = function(&["make"], "", &[]);
    make["overloads"] = json!([
        function(&["make"], "\u{fc}ber make(Id a)", &[("Id", &["Id"])]),
        function(&["make"], "Id make()", &[("Id", &["Id"])]),
    ]);
    for one in make["overloads"].as_array_mut().unwrap() {
        one["docs"] = Value::Null;
    }
    let doc = page("a.md", json!([make, class(&["Id"])]), &["make", "Id"]).await;
    let text = "\u{fc}ber make(Id a)\nId make()";
    let block = signature(&doc, text);
    assert_eq!(links(&block.children), ["Id -> #fk.Id", "Id -> #fk.Id"]);
    assert_eq!(plain_text(&block.children), text);
}

/// The specialization if it is documented, or else the template.
#[tokio::test]
async fn arguments_choose_the_specialization() {
    let text = "Vec v(Vec a, Vec b)";
    let items = json!([
        function(
            &["v"],
            text,
            &[
                ("Vec", &["Vec<bool>"]),
                ("Vec", &["Vec<int>"]),
                ("Vec", &["Gone<ns.Id>", "Inner"]),
            ],
        ),
        class(&["Vec"]),
        class(&["Vec<bool>"]),
    ]);
    let doc = page("a.md", items, &["v", "Vec", "Vec<bool>"]).await;
    let block = signature(&doc, text);
    assert_eq!(
        links(&block.children),
        ["Vec -> #fk.Vec<bool>", "Vec -> #fk.Vec"]
    );
    let target = block.children.iter().find_map(|n| match n {
        Node::PendingReference(r) => Some(r.target.as_str()),
        _ => None,
    });
    assert_eq!(target, Some("Gone.Inner"));
}

/// What a role does not take is not what the signature means, and an item
/// has no link to itself.
#[tokio::test]
async fn other_items_are_not_the_target() {
    let text = "stat stat(self s)";
    let items = json!([
        function(&["stat"], text, &[("stat", &["stat"])]),
        {
            "kind": "class", "path": ["Self"],
            "signature": {"text": "class Self", "links": [
                {"at": [6, 10], "target": ["Self"], "role": "type"}
            ]}
        },
    ]);
    let doc = page("a.md", items, &["stat", "Self"]).await;
    assert_eq!(links(&signature(&doc, text).children), [""; 0]);
    assert_eq!(signature(&doc, "class Self").children, []);
}

/// Links an extractor gets wrong are left out, the text is not.
#[tokio::test]
async fn links_outside_the_text_are_left_out() {
    let text = "\u{fc}a b";
    let link = |at: [u32; 2]| json!({"at": at, "target": ["Id"], "role": "type"});
    let items = json!([
        {"kind": "function", "path": ["f"], "signature": {"text": text, "links": [
            link([4, 5]), link([0, 1]), link([3, 2]), link([2, 2]), link([4, 5]), link([4, 99])
        ]}},
        class(&["Id"]),
    ]);
    let doc = page("a.md", items, &["f", "Id"]).await;
    let block = signature(&doc, text);
    assert_eq!(links(&block.children), ["b -> #fk.Id"]);
    assert_eq!(plain_text(&block.children), text);
}

/// A type with the name of the function is not the function.
#[tokio::test]
async fn items_of_one_name() {
    let text = "stat stat(stat s)";
    let pages = "```{fk:auto-function} stat\n```\n\n```{fk:auto-class} stat\n```\n";
    let items = json!([
        function(&["stat"], text, &[("stat", &["stat"])]),
        {"kind": "class", "path": ["stat"], "signature": {"text": "class stat", "links": [
            {"at": [6, 10], "target": ["stat"], "role": "type"}
        ]}},
    ]);
    let out = build(&[("a.md", pages)], json!({"items": items})).await;
    let doc = &out[0].0;
    assert_eq!(links(&signature(doc, text).children).len(), 1, "{doc:#?}");
    assert_eq!(signature(doc, "class stat").children, []);
}

/// On another page, and by the name a re-export gives it.
#[tokio::test]
async fn links_to_other_pages_and_reexported_names() {
    let text = "Id make(Alias a)";
    let items = json!([
        function(&["make"], text, &[("Id", &["Id"]), ("Alias", &["Alias"])]),
        class(&["Id"]),
        {"kind": {"other": "re-export"}, "path": ["Alias"], "reexport_of": ["Id"]},
    ]);
    let pages = [
        ("a.md", "```{fk:auto-function} make\n```\n"),
        ("b/c.md", "```{fk:auto-class} Id\n```\n"),
    ];
    let out = build(&pages, json!({"items": items})).await;
    assert_eq!(
        links(&signature(&out[0].0, text).children),
        ["Id -> b/c.md#fk.Id", "Alias -> b/c.md#fk.Id"]
    );
}

#[tokio::test]
async fn fallback_domains_have_links() {
    let text = "Id make()";
    let mut make = function(&["make"], text, &[("Id", &["Id"])]);
    make["domain"] = json!("tl");
    make["kind"] = json!("class");
    let mut id = class(&["Id"]);
    id["domain"] = json!("c");
    id["kind"] = json!("function");
    // Any item, to a role the domain does not have.
    make["signature"]["links"][0]["role"] = json!("thing");
    let page = "```{tl:auto-class} make\n```\n\n```{c:auto-function} Id\n```\n";
    let out = build_family(&[("a.md", page)], json!({"items": [make, id]})).await;
    let (doc, diagnostics) = &out.documents[0];
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(links(&signature(doc, text).children), ["Id -> #c.Id"]);
}

/// An editor asked for what is at an auto directive goes by the spans in it:
/// that is not a type in a signature.
#[tokio::test]
async fn links_in_signatures_have_no_span() {
    let items = json!([
        function(
            &["make"],
            "Id make(Other)",
            &[("Id", &["Id"]), ("Other", &["Other"])]
        ),
        class(&["Id"]),
    ]);
    let doc = page("a.md", items, &["make", "Id"]).await;
    let block = signature(&doc, "Id make(Other)");
    assert!(block.span.is_some());
    assert!(block.children.iter().all(|n| n.span().is_none()));
}
