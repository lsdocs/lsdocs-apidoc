//! Groups: which items are in them, what `auto-group` places, and where
//! links to an item shown in several places go.

#![allow(clippy::unwrap_used, clippy::panic)]

use lsdocs_plugin_sdk::doctree::{Document, Node, plain_text};
use lsdocs_plugin_sdk::testing::TestRun;
use serde_json::{Value, json};

use super::{block, build_family, build_run, codes, find, link_targets, links};

fn function(path: &[&str], docs: &str) -> Value {
    json!({"kind": "function", "path": path, "docs": docs})
}

fn module(path: &[&str], docs: &str, members: Vec<Value>) -> Value {
    json!({"kind": "module", "path": path, "docs": docs, "members": members})
}

/// `pkg` with `to_px` and `from_px` (tagged `units`), `other`, and a class
/// `Shape` with a method `area`, both tagged `shapes`.
fn pkg(docs: &str) -> Value {
    module(
        &["pkg"],
        docs,
        vec![
            function(&["pkg", "to_px"], "To.\n\n:group: units"),
            function(&["pkg", "other"], "Other."),
            function(&["pkg", "from_px"], "From.\n\n:group: units"),
            json!({
                "kind": "class", "path": ["pkg", "Shape"], "docs": "A shape.\n\n:group: shapes",
                "members": [{
                    "kind": "method", "path": ["pkg", "Shape", "area"],
                    "docs": "Its area.\n\n:group: shapes",
                }],
            }),
        ],
    )
}

fn group(name: &str) -> String {
    format!("```{{fk:auto-group}} {name}\n```\n")
}

fn place_module(name: &str) -> String {
    format!("```{{fk:auto-module}} {name}\n```\n")
}

fn page<'a>(out: &'a TestRun, source: &str) -> &'a Document {
    &out.documents
        .iter()
        .find(|(d, _)| d.source == source)
        .unwrap()
        .0
}

/// The names of the placed items under `nodes`, in document order, as the
/// last line of their signatures shows them.
fn shown(doc: &Document) -> Vec<String> {
    doc.descendants()
        .filter_map(|n| match n {
            Node::Custom(c) if c.kind == "api-item" => {
                let path: Vec<String> =
                    serde_json::from_value(c.attrs.get("scope").unwrap().clone()).unwrap();
                // Nothing the plugin keeps for itself is left on it.
                assert!(!c.attrs.contains_key("target") && !c.attrs.contains_key("grouped"));
                Some(path.join("."))
            }
            _ => None,
        })
        .collect()
}

/// The ids of the object targets, anchors and sections of `doc`.
fn ids(doc: &Document) -> Vec<String> {
    doc.descendants()
        .filter_map(|n| match n {
            Node::Section(s) => s.id.clone(),
            Node::ObjectTarget(t) => Some(t.id.clone()),
            Node::Anchor(a) => Some(a.id.clone()),
            _ => None,
        })
        .collect()
}

fn warnings(out: &TestRun) -> Vec<String> {
    out.project_diagnostics
        .iter()
        .chain(out.documents.iter().flat_map(|(_, d)| d))
        .map(|d| d.message.clone())
        .collect()
}

/// The page link targets give for the item `name`.
fn target_page(out: &TestRun, name: &str) -> String {
    let found: Vec<String> = link_targets(out)
        .into_iter()
        .filter(|(n, _, _)| n == name)
        .map(|(_, page, _)| page)
        .collect();
    assert_eq!(found.len(), 1, "{name}: {found:?}");
    found[0].clone()
}

// -- Membership ----------------------------------------------------------------

#[tokio::test]
async fn patterns_group_untagged_items_only() {
    let out = build_run(
        &[("a.md", &(group("all") + &group("units")))],
        json!({
            "items": [pkg("")],
            "groups": {"all": ["pkg.*"], "units": ["pkg.oth*"]},
        }),
    )
    .await;
    // `other` is in both; the tagged ones only where their tags say.
    assert_eq!(
        shown(page(&out, "a.md")),
        ["pkg.other", "pkg.to_px", "pkg.other", "pkg.from_px"]
    );
    assert_eq!(warnings(&out), Vec::<String>::new());
}

#[tokio::test]
async fn unmatched_pattern_warns_once() {
    let out = build_family(
        &[("a.md", "Text.\n")],
        json!({
            "items": super::family_items(),
            "groups": {"helpers": ["pkg.nope"], "c": ["lib.*"]},
        }),
    )
    .await;
    assert_eq!(
        warnings(&out),
        ["groups: `helpers`: no item matches `pkg.nope`"]
    );
    // A pattern that only fits a tagged item is no mistake.
    let out = build_run(
        &[("a.md", "Text.\n")],
        json!({"items": [pkg("")], "groups": {"x": ["pkg.to_px"]}}),
    )
    .await;
    assert_eq!(warnings(&out), Vec::<String>::new());
}

#[test]
fn bad_pattern_is_a_settings_error() {
    let family = super::Single::new(super::Fake);
    let check = |groups: Value| crate::family::check_settings(&family, &json!({"groups": groups}));
    let err = check(json!({"helpers": ["a.***"]})).unwrap_err();
    assert!(err.starts_with("groups: `helpers`: `a.***`"), "{err}");
    assert!(check(json!({"helpers": "a.*"})).is_err());
    assert!(check(json!({"helpers": ["a.*"]})).is_ok());
}

#[tokio::test]
async fn tag_on_an_item_without_auto_directive_warns() {
    let items = json!([{
        "kind": "module", "construct": "header", "path": ["geo.h"], "domain": "c",
        "docs": "A header.\n\n:group: io",
        "members": [{"kind": "function", "path": ["add"], "docs": "Adds.\n\n:group: io"}],
    }]);
    let out = build_family(
        &[(
            "a.md",
            "```{c:auto-group} io\n```\n\n```{c:auto-group} all\n```\n",
        )],
        json!({"items": items, "groups": {"all": ["*"]}}),
    )
    .await;
    assert_eq!(shown(page(&out, "a.md")), ["add"]);
    let found = warnings(&out);
    assert!(
        found.contains(&"`geo.h`: a header is not placed by a group (`io`)".to_owned()),
        "{found:?}"
    );
}

#[tokio::test]
async fn private_items_are_in_no_group() {
    let items = json!([module(
        &["pkg"],
        "",
        vec![
            function(&["pkg", "a"], ":group: g"),
            json!({"kind": "function", "path": ["pkg", "b"], "visibility": "private", "docs": ":group: g"}),
        ]
    )]);
    for (private, wanted) in [(false, vec!["pkg.a"]), (true, vec!["pkg.a", "pkg.b"])] {
        let out = build_run(
            &[("a.md", &group("g"))],
            json!({"items": items, "private": private}),
        )
        .await;
        assert_eq!(shown(page(&out, "a.md")), wanted);
    }
}

// -- Placing -------------------------------------------------------------------

#[tokio::test]
async fn group_on_a_page_places_its_items_in_order() {
    let md = format!("# Units\n\nBefore.\n\n{}\nAfter.\n", group("units"));
    let out = build_run(&[("a.md", &md)], json!({"items": [pkg("")]})).await;
    let a = page(&out, "a.md");
    assert_eq!(shown(a), ["pkg.to_px", "pkg.from_px"]);
    let text = plain_text(&a.children);
    assert!(text.contains("To.") && !text.contains("group"), "{text}");
    assert_eq!(warnings(&out), Vec::<String>::new());

    // The class shows its method already.
    let out = build_run(&[("a.md", &group("shapes"))], json!({"items": [pkg("")]})).await;
    let a = page(&out, "a.md");
    assert_eq!(shown(a), ["pkg.Shape", "pkg.Shape.area"]);
    assert_eq!(codes(block(a, "fk.pkg.Shape")).len(), 2);

    let md = "```{fk:auto-group} shapes\n:no-members:\n```\n";
    let out = build_run(&[("a.md", md)], json!({"items": [pkg("")]})).await;
    let a = page(&out, "a.md");
    assert_eq!(shown(a), ["pkg.Shape", "pkg.Shape.area"]);
    assert_eq!(codes(block(a, "fk.pkg.Shape")).len(), 1);
}

#[tokio::test]
async fn submodule_in_a_group_is_not_left_out() {
    let items = json!([module(
        &["pkg"],
        ":group: all",
        vec![
            module(&["pkg", "sub"], ":group: all", vec![]),
            function(&["pkg", "f"], ":group: all"),
        ]
    )]);
    let out = build_run(&[("a.md", &group("all"))], json!({"items": items})).await;
    assert_eq!(shown(page(&out, "a.md")), ["pkg", "pkg.f", "pkg.sub"]);
}

const LAYOUT: &str = "Draw.\n\n# Helpers\n\nThese convert.\n\n```{fk:auto-group} units\n```\n";

/// The names of the items placed inside the section titled `title`.
fn shown_in_section(doc: &Document, title: &str) -> Vec<String> {
    let section = doc
        .descendants()
        .find(|n| match n {
            Node::Section(s) => {
                matches!(s.children.first(), Some(Node::Heading(h)) if plain_text(&h.children) == title)
            }
            _ => false,
        })
        .unwrap();
    let mut inner = Document::new("section");
    inner.children = section.children().to_vec();
    shown(&inner)
}

#[tokio::test]
async fn group_in_a_doc_comment_lays_out_members() {
    let out = build_run(
        &[("a.md", &format!("# API\n\n{}", place_module("pkg")))],
        json!({"items": [pkg(LAYOUT)]}),
    )
    .await;
    let a = page(&out, "a.md");
    assert_eq!(
        shown(a),
        [
            "pkg",
            "pkg.to_px",
            "pkg.from_px",
            "pkg.other",
            "pkg.Shape",
            "pkg.Shape.area"
        ]
    );
    assert_eq!(shown_in_section(a, "Helpers"), ["pkg.to_px", "pkg.from_px"]);
    assert_eq!(warnings(&out), Vec::<String>::new());
    find(a, "fk.pkg.to_px");

    let md = "```{fk:auto-module} pkg\n:no-members:\n```\n";
    let out = build_run(&[("a.md", md)], json!({"items": [pkg(LAYOUT)]})).await;
    assert_eq!(
        shown(page(&out, "a.md")),
        ["pkg", "pkg.to_px", "pkg.from_px"]
    );
}

#[tokio::test]
async fn group_in_a_doc_comment_takes_direct_members_only() {
    let docs = "```{fk:auto-group} shapes\n:no-members:\n```\n";
    let md = "```{fk:auto-module} pkg\n:no-members:\n```\n";
    let out = build_run(&[("a.md", md)], json!({"items": [pkg(docs)]})).await;
    assert_eq!(shown(page(&out, "a.md")), ["pkg", "pkg.Shape"]);
}

#[tokio::test]
async fn named_member_in_a_doc_comment_is_shown_once() {
    let docs = "Draw.\n\n# Helpers\n\n```{fk:auto-function} to_px\n```\n";
    let out = build_run(
        &[("a.md", &place_module("pkg"))],
        json!({"items": [pkg(docs)]}),
    )
    .await;
    let a = page(&out, "a.md");
    assert_eq!(shown_in_section(a, "Helpers"), ["pkg.to_px"]);
    assert_eq!(shown(a).iter().filter(|n| *n == "pkg.to_px").count(), 1);
    assert_eq!(warnings(&out), Vec::<String>::new());
}

#[tokio::test]
async fn empty_group_warns() {
    let out = build_run(&[("a.md", &group("helprs"))], json!({"items": [pkg("")]})).await;
    let (_, diagnostics) = &out.documents[0];
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(
        diagnostics[0].message,
        "fk:auto-group: no item in group `helprs`"
    );
    assert!(diagnostics[0].span.is_some());

    let out = build_run(
        &[("a.md", &place_module("pkg"))],
        json!({"items": [pkg(&group("helprs"))]}),
    )
    .await;
    assert_eq!(
        warnings(&out),
        ["fk:auto-group: no item in group `helprs` among the members of `pkg`"]
    );
}

#[tokio::test]
async fn group_names_hold_spaces_and_case() {
    let items = json!([module(
        &["pkg"],
        "",
        vec![
            function(&["pkg", "a"], ":group: File formats"),
            function(&["pkg", "b"], ":group: file formats"),
        ]
    )]);
    let out = build_run(&[("a.md", &group("File formats"))], json!({"items": items})).await;
    assert_eq!(shown(page(&out, "a.md")), ["pkg.a"]);
}

#[tokio::test]
async fn group_inside_its_own_item_ends() {
    let docs = format!(":group: all\n\n{}", group("all"));
    let items = json!([module(
        &["pkg"],
        &docs,
        vec![function(&["pkg", "f"], ":group: all")]
    )]);
    let out = build_run(&[("a.md", &group("all"))], json!({"items": items})).await;
    assert_eq!(shown(page(&out, "a.md")), ["pkg", "pkg.f"]);
}

#[test]
fn every_domain_has_auto_group() {
    let syntax = super::family_syntax(&super::TestFamily, None);
    for name in ["tl:auto-group", "tla:auto-group", "c:auto-group"] {
        assert!(syntax.directives.iter().any(|d| d.name == name), "{name}");
    }
}

/// Each domain's directives are expanded in the other's doc comments.
#[tokio::test]
async fn directives_of_either_domain_expand_in_doc_comments() {
    let items = json!([
        {"kind": "module", "path": ["lib"], "domain": "c", "construct": "header", "members": [
            {"kind": "function", "path": ["add"], "docs": "```{tl:auto-class} app.K\n```\n"},
        ]},
        {"kind": "module", "path": ["app"], "domain": "tl", "members": [
            // Placed inside itself: not shown again.
            {"kind": "class", "path": ["app", "K"], "docs": "K.\n\n```{c:auto-function} add\n```\n"},
        ]},
    ]);
    let out = build_family(
        &[("a.md", "```{c:auto-function} add\n```\n")],
        json!({"items": items}),
    )
    .await;
    let a = page(&out, "a.md");
    assert_eq!(shown(a), ["add", "app.K"]);
    assert!(!a.descendants().any(|n| matches!(n, Node::Directive(_))));
}

// -- Targets -------------------------------------------------------------------

#[tokio::test]
async fn native_scope_wins_over_a_group_on_an_earlier_page() {
    let out = build_run(
        &[
            ("a.md", &group("units")),
            ("m.md", "{fk:func}`pkg.to_px`\n"),
            ("z.md", &place_module("pkg")),
        ],
        json!({"items": [pkg("")]}),
    )
    .await;
    assert_eq!(target_page(&out, "pkg.to_px"), "z.md");
    assert_eq!(shown(page(&out, "a.md")), ["pkg.to_px", "pkg.from_px"]);
    assert_eq!(ids(page(&out, "a.md")), Vec::<String>::new());
    find(page(&out, "z.md"), "fk.pkg.to_px");
    assert_eq!(
        links(&page(&out, "m.md").children),
        ["pkg.to_px() -> z.md#fk.pkg.to_px"]
    );
    assert_eq!(warnings(&out), Vec::<String>::new());
}

#[tokio::test]
async fn between_groups_the_source_path_wins() {
    let out = build_run(
        &[("b.md", &group("units")), ("B.md", &group("units"))],
        json!({"items": [pkg("")]}),
    )
    .await;
    assert_eq!(target_page(&out, "pkg.to_px"), "B.md");
    assert_eq!(ids(page(&out, "b.md")), Vec::<String>::new());
    assert_eq!(warnings(&out), Vec::<String>::new());
}

#[tokio::test]
async fn comment_placements_rank_as_their_item() {
    let items = json!([module(
        &["pkg"],
        ":group: mods\n\n```{fk:auto-function} f\n```\n",
        vec![function(&["pkg", "f"], "F."),]
    ),]);
    let named = "```{fk:auto-function} pkg.f\n```\n";
    let out = build_run(
        &[("a.md", &group("mods")), ("z.md", named)],
        json!({"items": items}),
    )
    .await;
    assert_eq!(target_page(&out, "pkg.f"), "z.md");
    assert_eq!(target_page(&out, "pkg"), "a.md");
    assert_eq!(shown(page(&out, "a.md")), ["pkg", "pkg.f"]);
    assert_eq!(ids(page(&out, "a.md")), ["fk.pkg"]);
    assert_eq!(warnings(&out), Vec::<String>::new());
}

#[tokio::test]
async fn group_showings_never_warn() {
    let named = "```{fk:auto-function} pkg.to_px\n```\n";
    let two = |a: &str, b: &str| format!("{a}\n{b}");
    for md in [two(&group("units"), named), two(named, &group("units"))] {
        let out = build_run(&[("a.md", &md)], json!({"items": [pkg("")]})).await;
        assert_eq!(warnings(&out), Vec::<String>::new());
        assert_eq!(
            ids(page(&out, "a.md"))
                .iter()
                .filter(|i| *i == "fk.pkg.to_px")
                .count(),
            1
        );
    }
    // Shown by a group in the module's comment, then named: fine once.
    let once = two(&place_module("pkg"), named);
    let out = build_run(&[("a.md", &once)], json!({"items": [pkg(LAYOUT)]})).await;
    assert_eq!(warnings(&out), Vec::<String>::new());
    let out = build_run(
        &[("a.md", &two(&once, named))],
        json!({"items": [pkg(LAYOUT)]}),
    )
    .await;
    assert_eq!(
        warnings(&out),
        ["`fk:auto-function`: `pkg.to_px` is already placed on `a.md`"]
    );
}

#[tokio::test]
async fn no_members_then_members() {
    let out = build_run(
        &[
            ("a.md", "```{fk:auto-class} pkg.Shape\n:no-members:\n```\n"),
            ("b.md", "```{fk:auto-class} pkg.Shape\n```\n"),
        ],
        json!({"items": [pkg("")]}),
    )
    .await;
    assert_eq!(target_page(&out, "pkg.Shape"), "a.md");
    assert_eq!(target_page(&out, "pkg.Shape.area"), "b.md");
    assert_eq!(ids(page(&out, "b.md")), ["fk.pkg.Shape.area"]);
}

#[tokio::test]
async fn shown_twice_on_one_page_has_one_target() {
    let md = format!("{}\n{}", group("units"), group("units"));
    let out = build_run(&[("a.md", &md)], json!({"items": [pkg("")]})).await;
    let a = page(&out, "a.md");
    assert_eq!(shown(a).len(), 4);
    assert_eq!(ids(a), ["fk.pkg.to_px", "fk.pkg.from_px"]);
}

#[tokio::test]
async fn second_showing_keeps_no_written_ids() {
    let docs = ":group: g\n\n(units)=\n# Units\n\nText.\n\n```{fk:function} extra(x)\n```\n";
    let items = json!([module(&["pkg"], "", vec![function(&["pkg", "f"], docs)])]);
    let md = format!("{}\n{}", group("g"), group("g"));
    let out = build_run(&[("a.md", &md)], json!({"items": items})).await;
    let a = page(&out, "a.md");
    assert_eq!(shown(a).iter().filter(|n| *n == "pkg.f").count(), 2);
    let mut found = ids(a);
    // A label shares its section's id.
    found.dedup();
    let count = |id: &str| found.iter().filter(|i| *i == id).count();
    assert_eq!((count("units"), count("fk.pkg.f")), (1, 1), "{found:?}");
    assert_eq!(
        found.iter().filter(|i| i.ends_with("extra")).count(),
        1,
        "{found:?}"
    );
}

#[tokio::test]
async fn named_twice_still_warns_beside_a_group() {
    let named = "```{fk:auto-function} pkg.to_px\n```\n";
    let out = build_run(
        &[("a.md", named), ("b.md", named), ("c.md", &group("units"))],
        json!({"items": [pkg("")]}),
    )
    .await;
    assert_eq!(
        warnings(&out),
        ["`fk:auto-function`: `pkg.to_px` is already placed on `a.md`"]
    );
}

/// References in a showing that is not the target still resolve.
#[tokio::test]
async fn references_work_in_every_showing() {
    let items = json!([module(
        &["pkg"],
        "",
        vec![
            function(
                &["pkg", "f"],
                ":group: g\n\nSee {fk:func}`f` and {fk:func}`h`."
            ),
            function(&["pkg", "h"], "H."),
        ]
    )]);
    let out = build_run(
        &[("a.md", &group("g")), ("z.md", &place_module("pkg"))],
        json!({"items": items}),
    )
    .await;
    assert_eq!(
        links(&page(&out, "a.md").children),
        ["f() -> z.md#fk.pkg.f", "h() -> z.md#fk.pkg.h"]
    );
}

// -- Markup --------------------------------------------------------------------

#[tokio::test]
async fn tags_after_a_heading_in_restructuredtext() {
    let docs = "Draw.\n\nDetails\n~~~~~~~\n\nText.\n\n:group: units";
    let out = build_run(
        &[("a.md", &group("units"))],
        json!({"items": [module(&["pkg"], "", vec![function(&["pkg", "f"], docs)])], "doc_format": "rst"}),
    )
    .await;
    assert_eq!(shown(page(&out, "a.md")), ["pkg.f"]);
    assert!(!plain_text(&page(&out, "a.md").children).contains("units"));
}

/// What stands in for a tag is not taken for the author's whitespace, and
/// what follows it is still found in the source.
#[tokio::test]
async fn removed_tags_bring_no_findings() {
    let docs = "One.\n:group: units\nUse see:fk:func:`f` here.";
    let items = json!([{
        "kind": "module", "path": ["pkg"],
        "members": [{
            "kind": "function", "path": ["pkg", "f"], "docs": docs,
            "docs_map": lsdocs_apidoc::docs_map_of_lines(docs, &[100, 200, 300]),
            "location": {"file": "src/pkg.fk", "line": 1},
        }],
    }]);
    let out = build_run(
        &[("a.md", &group("units"))],
        json!({"items": items, "doc_format": "rst"}),
    )
    .await;
    let found = super::lint(&out);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        (found[0].0.as_str(), found[0].2),
        ("role-glued-to-text", 307)
    );
}

// -- Cycles --------------------------------------------------------------------

/// Whether links to every indexed item find it on its page.
fn assert_targets_exist(out: &TestRun) {
    for (name, source, anchor) in link_targets(out) {
        let found = ids(page(out, &source))
            .iter()
            .filter(|i| **i == anchor)
            .count();
        assert_eq!(found, 1, "{name}: {source}#{anchor}");
    }
}

#[tokio::test]
async fn items_in_a_cycle_have_their_targets() {
    let bare = "```{fk:auto-module} pkg\n:no-members:\n```\n";
    let items = json!([module(
        &["pkg"],
        "```{fk:auto-function} pkg.f\n```\n",
        vec![
            function(&["pkg", "f"], "```{fk:auto-module} pkg\n```\n"),
            function(&["pkg", "g"], "G."),
        ]
    )]);
    let out = build_run(&[("a.md", bare)], json!({"items": items})).await;
    assert_eq!(shown(page(&out, "a.md")), ["pkg", "pkg.f"]);
    assert_targets_exist(&out);
    // `f` on its own shows the module, with `g`.
    let named = "```{fk:auto-function} pkg.f\n```\n";
    for pages in [format!("{bare}\n{named}"), format!("{named}\n{bare}")] {
        let out = build_run(&[("a.md", &pages)], json!({"items": items})).await;
        assert!(shown(page(&out, "a.md")).contains(&"pkg.g".to_owned()));
        assert_targets_exist(&out);
        assert_eq!(target_page(&out, "pkg.g"), "a.md");
    }
}

#[tokio::test]
async fn cycles_across_domains_have_their_targets() {
    let items = json!([
        {"kind": "module", "path": ["lib"], "domain": "c", "construct": "header", "members": [
            {"kind": "function", "path": ["add"], "docs": "```{tl:auto-module} app\n```\n"},
        ]},
        {"kind": "module", "path": ["app"], "domain": "tl", "members": [
            {"kind": "class", "path": ["app", "K"], "docs": "```{c:auto-function} add\n```\n"},
            {"kind": "class", "path": ["app", "L"], "docs": "```{tl:auto-module} app\n```\n"},
        ]},
    ]);
    for md in [
        "```{c:auto-function} add\n```\n",
        "```{tl:auto-class} app.L\n```\n",
    ] {
        let out = build_family(&[("a.md", md)], json!({"items": items})).await;
        assert_targets_exist(&out);
    }
}

#[tokio::test]
async fn warnings_of_a_comment_are_given_once_a_page() {
    let docs = ":group: g\n\n```{fk:auto-group} none\n```\n";
    let items = json!([module(&["pkg"], "", vec![function(&["pkg", "f"], docs)])]);
    let md = format!("{}\n{}", group("g"), group("g"));
    let out = build_run(&[("a.md", &md)], json!({"items": items})).await;
    assert_eq!(
        warnings(&out),
        ["fk:auto-group: no item in group `none` among the members of `pkg.f`"]
    );
}

#[tokio::test]
async fn tags_of_items_sharing_a_name_all_count() {
    let twice = |tag: &str| function(&["pkg", "f"], &format!("F.\n\n:group: {tag}"));
    let out = build_run(
        &[("guide.md", &format!("{}\n{}", group("a"), group("b")))],
        json!({"items": [module(&["pkg"], "", vec![twice("a"), twice("b")])]}),
    )
    .await;
    assert_eq!(shown(page(&out, "guide.md")), ["pkg.f", "pkg.f"]);
}

/// Two items may share a name, as a class and a function do: each is in the
/// groups its own comment or a pattern says.
#[tokio::test]
async fn items_of_one_name_are_each_in_their_groups() {
    let items = |class: &str, function_docs: &str| {
        let class = json!({"kind": "class", "path": ["pkg", "f"], "docs": class});
        json!([module(
            &["pkg"],
            "",
            vec![class, function(&["pkg", "f"], function_docs)]
        )])
    };
    let signatures = async |items: Value, name: &str, groups: Value| {
        let options = json!({"items": items, "groups": groups});
        let out = build_run(&[("a.md", &group(name))], options).await;
        assert_eq!(warnings(&out), [""; 0]);
        ids(page(&out, "a.md"))
    };
    let both = ["fk.pkg.f", "fk.pkg.f-function"];
    let tagged = items("C.\n\n:group: g", "F.\n\n:group: g");
    assert_eq!(signatures(tagged, "g", json!({})).await, both);
    let by_pattern = json!({"g": ["pkg.f"]});
    assert_eq!(signatures(items("", ""), "g", by_pattern).await, both);

    let apart = items("C.\n\n:group: a", "F.\n\n:group: b");
    assert_eq!(signatures(apart.clone(), "a", json!({})).await, both[..1]);
    assert_eq!(signatures(apart, "b", json!({})).await, both[1..]);

    // The comment of `pkg` lays both out.
    let mut within = items("C.\n\n:group: g", "F.\n\n:group: g");
    within[0]["docs"] = json!(group("g"));
    let md = place_module("pkg");
    let out = build_run(&[("a.md", &md)], json!({"items": within})).await;
    assert_eq!(warnings(&out), [""; 0]);
    assert_eq!(shown(page(&out, "a.md")), ["pkg", "pkg.f", "pkg.f"]);
}

/// What an item of the group shows is not placed again, but another of its
/// name is.
#[tokio::test]
async fn a_member_is_told_from_another_of_its_name() {
    let mut top = module(&["pkg"], "", vec![]);
    top["members"] = json!([
        {
            "kind": "class", "path": ["pkg", "C"], "docs": "C.\n\n:group: g",
            "members": [{"kind": "method", "path": ["pkg", "C", "x"], "docs": "M.\n\n:group: g"}],
        },
        {"kind": "function", "path": ["pkg", "C", "x"], "docs": "Apart.\n\n:group: g"},
    ]);
    let out = build_run(&[("a.md", &group("g"))], json!({"items": [top]})).await;
    assert_eq!(shown(page(&out, "a.md")), ["pkg.C", "pkg.C.x", "pkg.C.x"]);
    let text = plain_text(&page(&out, "a.md").children);
    assert_eq!(text.matches("Apart.").count(), 1, "{text}");
}

/// Each of two items of one name lays out its own members.
#[tokio::test]
async fn a_comment_places_the_members_of_its_own_item() {
    let item = |kind: &str, member: &str| {
        json!({
            "kind": kind, "path": ["S"], "docs": group("g"),
            "members": [
                {"kind": "method", "path": ["S", member], "docs": format!("{member}.\n\n:group: g")},
            ],
        })
    };
    let options = json!({"items": [item("class", "a"), item("function", "b")]});
    for (construct, member) in [("class", "S.a"), ("function", "S.b")] {
        let md = format!("```{{fk:auto-{construct}}} S\n```\n");
        let out = build_run(&[("a.md", &md)], options.clone()).await;
        assert_eq!(warnings(&out), [""; 0]);
        assert_eq!(shown(page(&out, "a.md")), ["S", member], "{construct}");
    }
}
