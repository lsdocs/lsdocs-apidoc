//! The parts of an item: its signatures, what is below them, and the
//! titled parts of its documentation.

#![allow(clippy::unwrap_used, clippy::panic)]

use lsdocs_apidoc::SignatureLink;
use lsdocs_plugin_sdk::doctree::{Custom, Document, Node, plain_text};
use serde_json::{Value, json};

use super::{Fake, block, body, build, items, shown_block};
use crate::{Language, OwnName};

/// The parts of the item `node` is: `item(signature body(item(signature)))`,
/// without the nodes that are none.
fn shape(node: &Node) -> String {
    let mut out = Vec::new();
    parts(node, &mut out);
    out.join(" ")
}

fn parts(node: &Node, out: &mut Vec<String>) {
    let mut inner = Vec::new();
    for child in node.children() {
        parts(child, &mut inner);
    }
    let name = match node {
        Node::Custom(c) => match c.kind.strip_prefix("api-") {
            Some("field") => format!("field:{}", c.attrs["name"].as_str().unwrap()),
            Some(name) => name.to_owned(),
            None => return out.extend(inner),
        },
        _ => return out.extend(inner),
    };
    out.push(match inner.is_empty() {
        true => name,
        false => format!("{name}({})", inner.join(" ")),
    });
}

/// `text` as a page, without problems.
async fn page(text: &str, options: Value) -> Document {
    let out = build(&[("a.md", text)], options).await;
    let (doc, diagnostics) = out.into_iter().next().unwrap();
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    doc
}

fn custom(node: &Node) -> &Custom {
    match node {
        Node::Custom(c) => c,
        _ => panic!("{node:#?}"),
    }
}

const GREETER: &str = "```{fk:auto-class} pkg.Greeter\n```\n";

#[tokio::test]
async fn an_item_has_a_signature_and_a_body() {
    let options = json!({"items": items(), "doc_style": "google"});
    let doc = page(GREETER, options).await;
    let greeter = block(&doc, "fk.pkg.Greeter");
    assert_eq!(
        shape(greeter),
        "item(signature body(item(signature body(field:parameters field:returns))))"
    );
    // The target, the signature and the body, and nothing beside them.
    let [Node::ObjectTarget(_), signature, below] = greeter.children() else {
        panic!("{greeter:#?}")
    };
    assert!(matches!(signature.children(), [Node::CodeBlock(_)]));
    assert_eq!(plain_text(below.children()[0].children()), "Greets people.");
    // They are where the directive is, for editors.
    assert!(signature.span().is_some() && below.span().is_some());
}

#[tokio::test]
async fn an_item_without_documentation_has_no_body() {
    // The second says nothing that is shown.
    for docs in ["", "```{fk:current-module} pkg\n```\n"] {
        let items = json!([{"kind": "function", "path": ["f"], "docs": docs}]);
        let doc = page("```{fk:auto-function} f\n```\n", json!({"items": items})).await;
        assert_eq!(shape(block(&doc, "fk.f")), "item(signature)", "{docs}");
    }
}

/// A class with these `overloads`, the documentation of each.
fn overloaded(overloads: [&str; 2]) -> Value {
    let overloads = overloads.map(|docs| {
        json!({"kind": "class", "path": ["C"], "docs": docs, "signature": {"text": "class C"}})
    });
    json!({
        "kind": "class", "path": ["C"], "overloads": overloads,
        "members": [{"kind": "method", "path": ["C", "m"]}]
    })
}

#[tokio::test]
async fn overloads_with_a_comment_each() {
    let text = "```{fk:auto-class} C\n:with-summary:\n```\n";
    let options = json!({"items": [overloaded(["One.", "Two."])]});
    let doc = page(text, options).await;
    let item = block(&doc, "fk.C");
    assert_eq!(
        shape(item),
        "item(signature body signature body(item(signature)))"
    );
    let two = body(item);
    assert_eq!(plain_text(two[0].children()), "Two.");
    assert!(two.iter().any(|n| matches!(n, Node::Table(_))), "{two:#?}");

    // So is what a re-export stands for.
    let mut other = overloaded(["One.", "Two."]);
    other["kind"] = json!({"other": "re-export"});
    other["reexport_of"] = json!(["D"]);
    let items = json!([other, {"kind": "class", "path": ["D"]}]);
    let text = "```{fk:auto-class} D\n```\n\n```{fk:auto-module} M\n```\n";
    let items = json!([items[1], {"kind": "module", "path": ["M"], "members": [items[0]]}]);
    let doc = page(text, json!({ "items": items })).await;
    let item = shown_block(&doc, &["C"]);
    let texts: Vec<_> = body(item)
        .iter()
        .map(|n| plain_text(n.children()))
        .collect();
    assert_eq!(texts[..2], ["Two.", "Re-export of D."]);
}

#[tokio::test]
async fn overloads_sharing_a_comment() {
    let mut item = overloaded(["", "Both."]);
    item["members"] = json!([]);
    let doc = page("```{fk:auto-class} C\n```\n", json!({"items": [item]})).await;
    let item = block(&doc, "fk.C");
    assert_eq!(shape(item), "item(signature body)");
    assert_eq!(super::codes(item), ["class C\nclass C"]);
}

#[tokio::test]
async fn an_item_described_by_hand() {
    let text = "````{fk:function} f(x)\nSays.\n\n```{fk:method} m()\n```\n````\n\n\
                ```{fk:function} g()\n```\n\n\
                ````{fk:function} h()\n```{fk:current-module} pkg\n```\n````\n";
    let doc = page(text, json!({"items": []})).await;
    let f = block(&doc, "fk.f");
    assert_eq!(shape(f), "item(signature body(item(signature)))");
    assert!(f.children().iter().all(|n| n.span().is_some()));
    assert_eq!(plain_text(body(f)[0].children()), "Says.");
    assert_eq!(shape(block(&doc, "fk.g")), "item(signature)");
    assert_eq!(shape(block(&doc, "fk.h")), "item(signature)");
}

/// A title that is only the kind's name is the renderer's to give.
#[tokio::test]
async fn an_admonition_named_as_its_kind_has_no_title() {
    let docs = "Does.\n\nNote:\n    Mind.\n\nNotes:\n    More.\n\nWarnings:\n    Hot.\n";
    let item = json!({
        "kind": "function", "path": ["pkg", "f"], "docs": docs, "deprecated": "Use g.",
    });
    let doc = page(
        "```{fk:auto-function} pkg.f\n```\n",
        json!({"items": [item], "doc_style": "google"}),
    )
    .await;
    let titles: Vec<_> = doc
        .descendants()
        .filter_map(|n| match n {
            Node::Admonition(a) => Some((a.kind.as_str(), a.title.as_deref())),
            _ => None,
        })
        .collect();
    assert_eq!(
        titles,
        [
            ("deprecated", None),
            ("note", None),
            ("note", Some("Notes")),
            ("warning", Some("Warnings")),
        ]
    );
}

#[tokio::test]
async fn each_titled_part_is_a_field() {
    let jsdoc = "Does.\n\n@param a A.\n@typeParam T A type.\n@returns It.\n@yields More.\n\
                 @throws E Never.\n@property p A part.\n@example\nf()\n@note Mind.\n\
                 @Usage\nSo.\n@see g\n";
    let doxygen = "Does.\n\n\\param a A.\n\\tparam T A type.\n\\return It.\n\\retval 0 None.\n\
                   \\throws E Never.\n\\pre So.\n\\see g\n";
    let (parameters, types) = (
        ("parameters", "Parameters"),
        ("type-parameters", "Type parameters"),
    );
    let (returns, raises) = (("returns", "Returns"), ("raises", "Raises"));
    let see_also = ("see-also", "See also");
    for (style, docs, expected) in [
        (
            "jsdoc",
            jsdoc,
            vec![
                parameters,
                types,
                returns,
                ("yields", "Yields"),
                raises,
                ("attributes", "Attributes"),
                ("examples", "Example"),
                ("section", "Usage"),
                see_also,
            ],
        ),
        (
            "doxygen",
            doxygen,
            vec![
                parameters,
                types,
                returns,
                ("return-values", "Return values"),
                raises,
                ("section", "Precondition"),
                see_also,
            ],
        ),
    ] {
        let items = json!([{"kind": "function", "path": ["f"], "docs": docs}]);
        let options = json!({"items": items, "doc_style": style});
        let doc = page("```{fk:auto-function} f\n```\n", options).await;
        let shown = body(block(&doc, "fk.f"));
        let fields: Vec<(String, String)> = shown
            .iter()
            .filter_map(|n| match n {
                Node::Custom(c) if c.kind == "api-field" => {
                    assert!(c.children.len() > 1, "{c:#?}");
                    let title = plain_text(c.children[0].children());
                    Some((c.attrs["name"].as_str().unwrap().to_owned(), title))
                }
                _ => None,
            })
            .collect();
        let expected: Vec<(String, String)> = expected
            .into_iter()
            .map(|(name, title)| (name.to_owned(), title.to_owned()))
            .collect();
        assert_eq!(fields, expected);
        let notes = shown
            .iter()
            .filter(|n| matches!(n, Node::Admonition(a) if a.kind == "note"));
        assert_eq!(notes.count(), usize::from(style == "jsdoc"));
    }
}

#[tokio::test]
async fn the_item_has_its_full_name() {
    let text = format!("{GREETER}\n```{{fk:function}} other.f()\n```\n");
    let doc = page(&text, json!({"items": items()})).await;
    let name = |id: &str| custom(block(&doc, id)).attrs["name"].clone();
    assert_eq!(name("fk.pkg.Greeter.greet"), "pkg.Greeter.greet");
    assert_eq!(name("fk.other.f"), "other.f");
}

/// What the item `id` asks to be listed as.
fn toc(doc: &Document, id: &str) -> Value {
    custom(block(doc, id)).attrs["toc"].clone()
}

fn title(doc: &Document, id: &str) -> String {
    toc(doc, id)["title"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn listed_items_have_a_title() {
    let doc = page(
        "```{fk:auto-module} pkg\n```\n\n```{fk:auto-module} pkg.sub\n```\n",
        json!({"items": items()}),
    )
    .await;
    let entry =
        |title: &str, name: &str, kind: &str| json!({"title": title, "name": name, "kind": kind});
    assert_eq!(toc(&doc, "fk.pkg"), entry("pkg", "pkg", "module"));
    assert_eq!(
        toc(&doc, "fk.pkg.Greeter"),
        entry("Greeter", "pkg.Greeter", "class")
    );
    assert_eq!(
        toc(&doc, "fk.pkg.Greeter.greet"),
        entry("greet", "pkg.Greeter.greet", "method")
    );
    // In no other on the page.
    assert_eq!(toc(&doc, "fk.pkg.sub"), entry("sub", "pkg.sub", "module"));
}

#[tokio::test]
async fn described_items_have_a_title() {
    // A module directive is no item its content is in.
    let text = "`````{fk:module} pkg\n````{fk:class} a.Stack\n\
                ```{fk:method} push()\n```\n````\n`````\n";
    let doc = page(text, json!({"items": []})).await;
    assert_eq!(title(&doc, "fk.pkg.a.Stack"), "Stack");
    assert_eq!(title(&doc, "fk.pkg.a.Stack.push"), "push");
}

fn stack() -> Value {
    let push = |class: &str| json!({"kind": "method", "path": [class, "push"]});
    json!([
        {"kind": "class", "path": ["Stack"], "members": [push("Stack"), push("Stack<Square>")]},
        {"kind": "class", "path": ["Stack<Circle>"], "members": [push("Stack<Circle>")]},
    ])
}

#[tokio::test]
async fn a_member_of_a_specialization() {
    let text = "```{fk:auto-class} Stack\n```\n\n```{fk:auto-class} Stack<Circle>\n```\n";
    let doc = page(text, json!({"items": stack()})).await;
    assert_eq!(title(&doc, "fk.Stack.push"), "push");
    assert_eq!(title(&doc, "fk.Stack<Square>.push"), "Stack<Square>.push");
    assert_eq!(title(&doc, "fk.Stack<Circle>.push"), "push");
    // In a class described by hand too.
    let text = "````{fk:class} Stack\n```{fk:auto-method} Stack<Square>.push\n```\n````\n";
    let doc = page(text, json!({"items": stack()})).await;
    assert_eq!(title(&doc, "fk.Stack<Square>.push"), "Stack<Square>.push");
}

/// One shown for its re-export has the name it has there, as in a summary.
#[tokio::test]
async fn a_reexported_item() {
    let items = json!([{"kind": "module", "path": ["geo"], "members": [
        {"kind": {"other": "re-export"}, "path": ["geo", "Box"], "reexport_of": ["geo", "shapes", "Square"]},
        {"kind": "module", "path": ["geo", "shapes"], "members": [
            {"kind": "class", "path": ["geo", "shapes", "Square"]}
        ]}
    ]}]);
    let doc = page("```{fk:auto-module} geo\n```\n", json!({ "items": items })).await;
    let expected = json!({"title": "Box", "name": "geo.shapes.Square", "kind": "class"});
    assert_eq!(toc(&doc, "fk.geo.shapes.Square"), expected);
}

#[tokio::test]
async fn a_second_showing_is_not_listed() {
    // The doc comment describes one more by hand.
    let mut items = items();
    let docs = "Greets.\n\n```{fk:method} wave()\n```\n";
    items[0]["members"][0]["docs"] = json!(docs);
    let text = format!(
        "{GREETER}\n```{{fk:auto-group}} g\n```\n\n```{{fk:function}} f()\n:noindex:\n```\n"
    );
    items[0]["members"][0]["groups"] = json!(["g"]);
    let doc = page(&text, json!({ "items": items })).await;
    let shown: Vec<(&str, bool, bool)> = doc
        .descendants()
        .filter_map(|n| match n {
            Node::Custom(c) if c.kind == "api-item" => Some((
                c.attrs["name"].as_str().unwrap(),
                matches!(c.children[0], Node::ObjectTarget(_)),
                c.attrs.contains_key("toc"),
            )),
            _ => None,
        })
        .collect();
    assert_eq!(
        shown,
        [
            ("pkg.Greeter", true, true),
            ("pkg.Greeter.wave", true, true),
            ("pkg.Greeter.greet", true, true),
            ("pkg.Greeter", false, false),
            ("pkg.Greeter.wave", false, false),
            ("pkg.Greeter.greet", false, false),
            ("f", false, false),
        ]
    );
}

#[tokio::test]
async fn placed_in_a_doc_comment() {
    let mut items = stack();
    items[0]["docs"] = json!("Holds.\n\n```{fk:auto-method} Stack<Square>.push\n```\n");
    let doc = page("```{fk:auto-class} Stack\n```\n", json!({ "items": items })).await;
    assert_eq!(
        shape(block(&doc, "fk.Stack")),
        "item(signature body(item(signature) item(signature)))"
    );
    assert_eq!(title(&doc, "fk.Stack<Square>.push"), "Stack<Square>.push");
}

/// `signature` with what is found of `name` in it as `[name]`; its links are
/// what is in `{}`.
fn found(signature: &str, name: &str, is_reexport: bool) -> String {
    let mut text = String::new();
    let mut links: Vec<SignatureLink> = Vec::new();
    for c in signature.chars() {
        let at = u32::try_from(text.len()).unwrap();
        match c {
            '{' => links.push(
                serde_json::from_value(json!({"at": [at, at], "target": ["T"], "role": "type"}))
                    .unwrap(),
            ),
            '}' => links.last_mut().unwrap().at[1] = at,
            c => text.push(c),
        }
    }
    let search = OwnName {
        signature: &text,
        name,
        separators: &["::", "."],
        links: &links,
        is_reexport,
    };
    for [start, end] in search.find().into_iter().rev() {
        text.insert(end as usize, ']');
        text.insert(start as usize, '[');
    }
    text
}

#[test]
fn the_own_name_is_found() {
    for (name, signature, expected) in [
        ("Greeter", "class Greeter(Base)", "class [Greeter](Base)"),
        ("x", "fn x(x: X)", "fn [x](x: X)"),
        ("Color", "{Color} Color()", "Color [Color]()"),
        ("max", "max_len(max)", "max_len([max])"),
        ("~Shape", "~Shape()", "[~Shape]()"),
        (
            "gr\u{f6}\u{df}e",
            "fn gr\u{f6}\u{df}e()",
            "fn [gr\u{f6}\u{df}e]()",
        ),
        ("Shape", "Self(int)", "Self(int)"),
        ("", "f()", "f()"),
        // The scope it is in.
        ("shapes", "module shapes.shapes", "module shapes.[shapes]"),
        ("a", "module a.a.a", "module a.a.[a]"),
        ("Shape", "Shape::Shape(int x)", "Shape::[Shape](int x)"),
        ("Vec", "Vec<Vec<T>>::Vec()", "Vec<Vec<T>>::[Vec]()"),
        ("a", "a.b", "[a].b"),
        // A keyword, or a type.
        (
            "property",
            "property property: int",
            "property [property]: int",
        ),
        ("async", "async m.async()", "async m.[async]()"),
        (
            "stat",
            "struct stat stat(int stat)",
            "struct stat [stat](int stat)",
        ),
        ("protocol", "@protocol protocol", "@protocol [protocol]"),
        (
            "property",
            "@property int property",
            "@property int [property]",
        ),
        (
            "Circle",
            "class Circle extends Circle",
            "class [Circle] extends Circle",
        ),
        (
            "async",
            "async function async()",
            "async function [async]()",
        ),
        (
            "static",
            "static readonly static: T",
            "static readonly [static]: T",
        ),
        ("fn", "pub fn r#fn(fn: u8)", "pub fn r#[fn](fn: u8)"),
        ("enum", "enum (key) enum", "enum (key) [enum]"),
        ("set", "void set (int set)", "void [set] (int set)"),
        (
            "type",
            "class type extends type",
            "class [type] extends type",
        ),
        ("new", "new (x: T): new", "[new] (x: T): new"),
        // A macro is what follows `#define`.
        ("stdin", "#define stdin stdin", "#define [stdin] stdin"),
        ("Bar", "#define Bar ns::Bar", "#define [Bar] ns::Bar"),
        ("define", "#define define 1", "#define [define] 1"),
        // What looks like the arguments of a scope.
        (
            "Out",
            "type Out = <fn() -> T as U>::Out;",
            "type [Out] = <fn() -> T as U>::Out;",
        ),
        (
            "type",
            "using type = p<a >= 4, b>::type",
            "using [type] = p<a >= 4, b>::type",
        ),
        ("f", "f<T>\nA<B>::c()", "[f]<T>\nA<B>::c()"),
        ("x", "a<x<T>>::b x()", "a<x<T>>::b [x]()"),
        ("x", "a<fn(x) -> T>::b x()", "a<fn(x) -> T>::b [x]()"),
        ("Box", "Box::~Box(Box)", "Box::~[Box](Box)"),
        ("a", "$a a$ a()", "$a a$ [a]()"),
        // Brackets.
        (
            "value",
            "enable_if_t<is_x<T>::value, T> value(T t)",
            "enable_if_t<is_x<T>::value, T> [value](T t)",
        ),
        (
            "begin",
            "decltype(declval<C>().begin()) begin(C &c)",
            "decltype(declval<C>().begin()) [begin](C &c)",
        ),
        (
            "aligned",
            "attr((aligned(8))) int aligned",
            "attr((aligned(8))) int [aligned]",
        ),
        ("key", "enum (key) key", "enum (key) [key]"),
        (
            "handler",
            "void (*handler)(int handler)",
            "void (*[handler])(int handler)",
        ),
        ("f", "a<() => f, f> f(f)", "a<() => f, f> [f](f)"),
        ("f", "a<(b < c)> f(f)", "a<(b < c)> [f](f)"),
        // There is only the scope.
        ("a", "a::b a::c", "[a]::b a::c"),
        // A string.
        ("f", "attr(\"f\") int f()", "attr(\"f\") int [f]()"),
        ("a.hpp", "#include \"a.hpp\"", "#include \"[a.hpp]\""),
        ("[\"a b\"]", "m[\"a b\"]: T", "m[[\"a b\"]]: T"),
        // Other spaces.
        (
            "operator==",
            "bool operator == (A)",
            "bool [operator ==] (A)",
        ),
        ("Vec<bool>", "struct Vec< bool >", "struct [Vec< bool >]"),
        ("operator bool", "operator  bool()", "[operator  bool]()"),
        ("ab", "a b()", "a b()"),
        ("a b", "ab()", "ab()"),
        ("a", "{a} b", "a b"),
        // Links in the name.
        ("a B c D e", "a {B} c {D} e", "[a] B [c] D [e]"),
        (
            "operator Box *",
            "operator {Box} *()",
            "[operator] Box [*]()",
        ),
        (
            "operator Box",
            "explicit operator {Box}()",
            "explicit [operator] Box()",
        ),
    ] {
        assert_eq!(found(signature, name, false), expected);
    }
}

#[test]
fn the_own_name_of_a_reexport_is_the_last() {
    for (name, signature, expected) in [
        (
            "from",
            "export * as from from \"a\"",
            "export * as [from] from \"a\"",
        ),
        (
            "from",
            "export { from } from \"a\"",
            "export { [from] } from \"a\"",
        ),
        (
            "from",
            "export { T as from } from \"a\"",
            "export { T as [from] } from \"a\"",
        ),
        (
            "string",
            "pub use std::string::T as string;",
            "pub use std::string::T as [string];",
        ),
        ("json", "pub use json::json;", "pub use json::[json];"),
        ("a", "from a.a import a", "from a.a import [a]"),
        (
            "a",
            "export { a as a } from \"a\"",
            "export { a as [a] } from \"a\"",
        ),
    ] {
        // Not a link: `found` reads braces as one.
        let signature = signature.replace(['{', '}'], "|");
        let expected = expected.replace(['{', '}'], "|");
        assert_eq!(found(&signature, name, true), expected);
    }
}

#[test]
fn links_in_any_order() {
    // The second holds the third.
    let links: Vec<SignatureLink> = [[8, 9], [2, 6], [4, 5]]
        .map(|at| json!({"at": at, "target": ["T"], "role": "type"}))
        .map(|link| serde_json::from_value(link).unwrap())
        .into();
    let search = OwnName {
        signature: "a b::c d e",
        name: "a b::c d e",
        separators: &["::"],
        links: &links,
        is_reexport: false,
    };
    assert_eq!(search.find(), [[0, 1], [7, 8], [9, 10]]);
}

#[test]
fn what_an_item_says_of_its_name() {
    let name = |item: Value| Fake.signature_names(&serde_json::from_value(item).unwrap());
    let link = json!({"at": [0, 1], "target": ["T"], "role": "type"});
    let linked = json!({"kind": "function", "path": ["T"],
        "signature": {"text": "T T()", "links": [link]}});
    assert_eq!(name(linked), [[2, 3]]);
    let reexport = json!({"kind": "function", "path": ["r"], "reexport_of": ["x", "r"],
        "signature": {"text": "use r as r"}});
    assert_eq!(name(reexport), [[9, 10]]);
    let scoped = json!({"kind": "function", "path": ["s"], "signature": {"text": "s.s()"}});
    assert_eq!(name(scoped), [[2, 3]]);
}

#[test]
fn links_that_are_not_in_the_text_are_none() {
    let links: Vec<SignatureLink> = [[0, 99], [3, 0], [0, 0]]
        .map(|at| serde_json::from_value(json!({"at": at, "target": ["T"], "role": "type"})))
        .into_iter()
        .collect::<Result<_, _>>()
        .unwrap();
    let search = OwnName {
        signature: "f()",
        name: "f",
        separators: &[],
        links: &links,
        is_reexport: false,
    };
    assert_eq!(search.find(), [[0, 1]]);
}

/// The names marked in the signatures of `item`, as they are there.
fn names(item: &Node) -> Vec<String> {
    let signature = custom(&item.children()[1]);
    let Node::CodeBlock(code) = &signature.children[0] else {
        panic!("{signature:?}")
    };
    let names = signature.attrs.get("names").cloned().unwrap_or(json!([]));
    let names: Vec<[usize; 2]> = serde_json::from_value(names).unwrap();
    names
        .iter()
        .map(|&[start, end]| format!("{start}:{}", &code.value[start..end]))
        .collect()
}

#[tokio::test]
async fn names_of_overloads_count_from_the_code() {
    let mut item = overloaded(["", "Both."]);
    item["members"] = json!([]);
    item["overloads"][0]["signature"]["text"] = json!("\u{fc} C(int)");
    let text = "```{fk:auto-class} C\n```\n\n```{fk:method} D.m(x)\n```\n";
    let doc = page(text, json!({"items": [item]})).await;
    // The second line starts at byte 10.
    assert_eq!(names(block(&doc, "fk.C")), ["3:C", "16:C"]);
    assert_eq!(names(block(&doc, "fk.D.m")), ["0:m"]);
}

#[tokio::test]
async fn a_signature_without_the_name() {
    let items = json!([
        {"kind": "function", "path": ["f"], "signature": {"text": "g()"}},
    ]);
    let doc = page("```{fk:auto-function} f\n```\n", json!({"items": items})).await;
    let signature = custom(&block(&doc, "fk.f").children()[1]);
    assert!(signature.attrs.is_empty(), "{signature:?}");
}
