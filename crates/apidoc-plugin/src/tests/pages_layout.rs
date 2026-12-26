//! The settings of generated pages, and which pages there are.

#![allow(clippy::unwrap_used, clippy::panic)]

use lsdocs_plugin_sdk::Setup;
use lsdocs_plugin_sdk::protocol::InitializeParams;
use lsdocs_plugin_sdk::testing::context_with_parsers;
use serde_json::{Value, json};

use super::{Fake, TestFamily};
use crate::pages::layout::{Page, lay_out};
use crate::pages::settings::PageSettings;
use crate::prepare::{self, Prepared};
use crate::{Family, Options, Single, extraction, family};

fn prepared<F: Family>(of: F, options: &Value) -> (std::sync::Arc<F>, Prepared) {
    let extracted = crate::extraction::Extract {
        items: serde_json::from_value(options["items"].clone()).unwrap(),
        ..Default::default()
    };
    let setup = Setup::with_settings(InitializeParams::default(), options.clone());
    let plugin = crate::plugin(Fake, "0.0.0");
    let ctx = context_with_parsers(&plugin, &setup, Vec::new());
    let read = Options::read(options).unwrap();
    let prepared = prepare::items(&of, &read, &extracted, &ctx).unwrap();
    (std::sync::Arc::new(of), prepared)
}

/// The pages of `items` with `pages` (and `root = "api"`), as `look` sees
/// them, and the warnings.
fn laid_out<F: Family, T>(
    of: F,
    items: &Value,
    pages: &Value,
    private: bool,
    look: impl Fn(&[Page<'_>]) -> T,
) -> (T, Vec<String>) {
    let mut pages = pages.clone();
    pages["root"] = json!("api");
    let options = json!({"items": items, "private": private});
    let (of, prepared) = prepared(of, &options);
    let settings = PageSettings::read(&*of, pages.as_object().unwrap()).unwrap();
    let (pages, diagnostics) = lay_out(&*of, &settings, &prepared);
    let warnings = diagnostics.into_iter().map(|d| d.message).collect();
    (look(&pages), warnings)
}

fn stems(items: &Value, pages: &Value) -> Vec<String> {
    let (stems, warnings) = laid_out(Single::new(Fake), items, pages, false, all_stems);
    assert!(warnings.is_empty(), "{warnings:?}");
    stems
}

fn all_stems(pages: &[Page<'_>]) -> Vec<String> {
    pages.iter().map(|p| p.stem.clone()).collect()
}

fn pkg() -> Value {
    json!([{"kind": "module", "path": ["pkg"], "members": [
        {"kind": "module", "path": ["pkg", "sub"], "members": [
            {"kind": "constant", "path": ["pkg", "sub", "LIMIT"]},
        ]},
        {"kind": "class", "path": ["pkg", "C"], "members": [
            {"kind": "method", "path": ["pkg", "C", "run"]},
        ]},
        {"kind": "function", "path": ["pkg", "f"]},
    ]}])
}

#[test]
fn each_split() {
    for (split, expected) in [
        (
            "module",
            &["api/index", "api/pkg/index", "api/pkg/sub/index"][..],
        ),
        (
            "class",
            &[
                "api/index",
                "api/pkg/index",
                "api/pkg/C",
                "api/pkg/sub/index",
            ],
        ),
        (
            "item",
            &[
                "api/index",
                "api/pkg/index",
                "api/pkg/C",
                "api/pkg/f",
                "api/pkg/sub/index",
                "api/pkg/sub/LIMIT",
            ],
        ),
    ] {
        assert_eq!(stems(&pkg(), &json!({"split": split})), expected, "{split}");
    }
    // By default, one for each module.
    assert_eq!(stems(&pkg(), &json!({})).len(), 3);
}

#[test]
fn pages_know_those_below() {
    let (below, _) = laid_out(
        Single::new(Fake),
        &pkg(),
        &json!({"split": "class"}),
        false,
        |pages| pages.iter().map(|p| p.below.clone()).collect::<Vec<_>>(),
    );
    assert_eq!(below, [vec![1], vec![2, 3], vec![], vec![]]);
}

#[test]
fn directory_for_each_domain() {
    let items = json!([
        {"kind": "module", "path": ["pkg"], "domain": "tl"},
        {"kind": "module", "construct": "header", "path": ["geo/point.h"], "domain": "c", "members": [
            {"kind": "function", "path": ["dist"]},
            {"kind": "namespace", "path": ["geo"], "members": [
                {"kind": "function", "path": ["geo", "area"]},
            ]},
        ]},
        // All it holds is on another page.
        {"kind": "module", "construct": "header", "path": ["geo/all.h"], "domain": "c", "members": [
            {"kind": "namespace", "path": ["io"]},
        ]},
    ]);
    let (pages, warnings) = laid_out(TestFamily, &items, &json!({}), false, |pages| {
        let titles = pages.iter().map(|p| p.title.clone()).collect::<Vec<_>>();
        (all_stems(pages), titles)
    });
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(
        pages.0,
        [
            "api/index",
            "api/tl/index",
            "api/tl/pkg/index",
            "api/c/index",
            "api/c/geo/point.h/index",
            "api/c/geo/index",
            "api/c/io/index",
        ]
    );
    assert_eq!(
        pages.1,
        ["API", "Test", "pkg", "C", "geo/point.h", "geo", "io"]
    );
}

#[test]
fn names_that_are_no_file_names() {
    let mut members = vec![
        json!({"kind": "class", "path": ["pkg", "Point"]}),
        json!({"kind": "function", "path": ["pkg", "point"]}),
        json!({"kind": "function", "path": ["pkg", "index"]}),
        json!({"kind": "function", "path": ["pkg", "operator/"]}),
        json!({"kind": "function", "path": ["pkg", ".."]}),
        json!({"kind": "class", "path": ["pkg", "Map<K, V>"]}),
    ];
    let of = |members: &[Value]| {
        let items = json!([{"kind": "module", "path": ["pkg"], "members": members}]);
        stems(&items, &json!({"split": "item"})).split_off(2)
    };
    assert_eq!(
        of(&members),
        [
            "api/pkg/Point",
            "api/pkg/point-function",
            "api/pkg/index-function",
            "api/pkg/operator-",
            "api/pkg/-",
            "api/pkg/Map-K,-V-",
        ]
    );
    members.reverse();
    assert_eq!(
        of(&members),
        [
            "api/pkg/Map-K,-V-",
            "api/pkg/-",
            "api/pkg/operator-",
            "api/pkg/index-function",
            "api/pkg/point",
            "api/pkg/Point-class",
        ]
    );
}

/// File systems count bytes, and two long names may start the same.
#[test]
fn long_names_fit_a_file_name() {
    let of = |name: &str| {
        let long = |end: &str| format!("{}{end}", name.repeat(300));
        let items = json!([{"kind": "module", "path": ["pkg"], "members": [
            {"kind": "function", "path": ["pkg", long("a")]},
            {"kind": "function", "path": ["pkg", long("b")]},
        ]}]);
        stems(&items, &json!({"split": "item"})).split_off(2)
    };
    for name in ["x", "\u{540d}", "\u{1f600}"] {
        let stems = of(name);
        assert_ne!(stems[0], stems[1]);
        for stem in stems {
            let file = stem.rsplit('/').next().unwrap();
            assert!((80..=230).contains(&file.len()), "{file}");
        }
    }
}

/// `x` and `x/index` have one address: the module keeps it. A number tells
/// apart what the construct does not.
#[test]
fn modules_and_items_of_one_name() {
    let items = json!([
        {"kind": "module", "path": ["pkg"], "members": [
            {"kind": "function", "path": ["pkg", "solve"]},
            {"kind": "module", "path": ["pkg", "solve"], "members": [
                {"kind": "function", "path": ["pkg", "solve", "now"]},
            ]},
            {"kind": "function", "path": ["pkg", "a?"]},
            {"kind": "function", "path": ["pkg", "a*"]},
            {"kind": "function", "path": ["pkg", "a|"]},
            // Overloads are one item.
            {"kind": "function", "path": ["pkg", "a|"]},
            {"kind": "function", "path": ["pkg", "aux"]},
        ]},
        {"kind": "module", "path": ["Pkg"], "members": [
            {"kind": "module", "path": ["Pkg", "index"]},
        ]},
    ]);
    assert_eq!(
        stems(&items, &json!({"split": "item"})),
        [
            "api/index",
            "api/pkg/index",
            "api/pkg/solve-function",
            "api/pkg/a-",
            "api/pkg/a--function",
            "api/pkg/a--function-2",
            "api/pkg/aux-function",
            "api/pkg/solve/index",
            "api/pkg/solve/now",
            "api/Pkg-module/index",
            "api/Pkg-module/index-module/index",
        ]
    );
}

#[test]
fn excluded_items_have_no_page() {
    let exclude = |patterns: Value, split: &str| {
        laid_out(
            Single::new(Fake),
            &pkg(),
            &json!({"exclude": patterns, "split": split}),
            false,
            all_stems,
        )
    };
    assert_eq!(
        exclude(json!(["pkg.sub"]), "item").0,
        ["api/index", "api/pkg/index", "api/pkg/C", "api/pkg/f"]
    );
    assert_eq!(
        exclude(json!(["pkg.C", "nope"]), "class"),
        (
            vec![
                "api/index".to_owned(),
                "api/pkg/index".to_owned(),
                "api/pkg/sub/index".to_owned()
            ],
            vec!["pages: `exclude`: no item matches `nope`".to_owned()]
        )
    );
}

#[test]
fn reexports_and_private_items() {
    let items = json!([{"kind": "module", "path": ["pkg"], "members": [
        {"kind": "class", "path": ["pkg", "D"], "reexport_of": ["pkg", "_in", "D"]},
        {"kind": "module", "path": ["pkg", "_in"], "visibility": "private", "members": [
            {"kind": "class", "path": ["pkg", "_in", "D"]},
        ]},
    ]}]);
    let of = |private| {
        let split = json!({"split": "item"});
        laid_out(Single::new(Fake), &items, &split, private, all_stems).0
    };
    assert_eq!(of(false), ["api/index", "api/pkg/index"]);
    assert_eq!(
        of(true),
        [
            "api/index",
            "api/pkg/index",
            "api/pkg/_in/index",
            "api/pkg/_in/D"
        ]
    );
}

#[test]
fn settings_that_are_wrong() {
    for (pages, message) in [
        (json!({"rot": "api"}), "`pages`: unknown key `rot`"),
        (
            json!({"split": "file"}),
            "`pages`: `split` must be `module`, `class` or `item`, not `file`",
        ),
        (
            json!({"markup": "html"}),
            "`pages`: `markup` must be `md` or `rst`, not `html`",
        ),
        (
            json!({"root": "../x"}),
            "`pages`: `root` must be a path in the source directory, not `../x`",
        ),
        (
            json!({"root": "/x"}),
            "`pages`: `root` must be a path in the source directory, not `/x`",
        ),
        (
            json!({"root": 1}),
            "`pages`: `root` must be a string, not `1`",
        ),
        (
            json!({"exclude": "a"}),
            "`pages`: `exclude` must be a list of patterns, not `\"a\"`",
        ),
        (
            json!({"context": 1}),
            "`pages`: `context` must be a table, not `1`",
        ),
    ] {
        let of = Single::new(Fake);
        let error = family::check_settings(&of, &json!({"pages": pages})).unwrap_err();
        assert!(error.starts_with(message), "{error}");
    }
}

/// What pages there are is no part of what is extracted.
#[test]
fn extraction_is_the_same() {
    let key = |settings: &Value| extraction::cache_key("1", settings, "");
    let without = json!({"paths": ["a"]});
    assert_eq!(
        key(&without),
        key(&json!({"paths": ["a"], "pages": {"root": "api"}}))
    );
    assert_ne!(key(&without), key(&json!({"paths": ["b"]})));
}

/// Two modules whose paths have the same parts: each has a directory, and
/// what is below it is there.
#[test]
fn modules_whose_paths_are_one_directory() {
    let items = json!([
        {"kind": "module", "path": ["geo"], "members": [
            {"kind": "namespace", "path": ["geo", "shapes"], "members": [
                {"kind": "namespace", "path": ["geo", "shapes", "in"]},
            ]},
        ]},
        {"kind": "module", "path": ["geo/shapes"], "members": [
            {"kind": "namespace", "path": ["geo/shapes", "in"]},
        ]},
    ]);
    assert_eq!(
        stems(&items, &json!({})),
        [
            "api/index",
            "api/geo/index",
            "api/geo/shapes-namespace/index",
            "api/geo/shapes-namespace/in/index",
            "api/geo/shapes/index",
            "api/geo/shapes/in/index",
        ]
    );
    let header = |members: Value| {
        json!([
            {"kind": "module", "construct": "header", "path": ["geo"], "domain": "c", "members": members},
        ])
    };
    let namespace = json!({"kind": "namespace", "path": ["geo"]});
    let of = |members| laid_out(TestFamily, &header(members), &json!({}), false, all_stems).0;
    assert_eq!(
        of(json!([{"kind": "function", "path": ["f"]}, namespace])),
        [
            "api/index",
            "api/c/index",
            "api/c/geo/index",
            "api/c/geo-namespace/index"
        ]
    );
    // The header has no page.
    assert_eq!(
        of(json!([namespace])),
        ["api/index", "api/c/index", "api/c/geo/index"]
    );
    // It has one for its doc comment.
    let documented = json!([{
        "kind": "module", "construct": "header", "path": ["geo.h"], "domain": "c",
        "docs": "Shapes.", "members": [namespace],
    }]);
    assert_eq!(
        laid_out(TestFamily, &documented, &json!({}), false, all_stems).0,
        [
            "api/index",
            "api/c/index",
            "api/c/geo.h/index",
            "api/c/geo/index"
        ]
    );
}

/// The namespaces a header opens are not the header's: others open them.
#[test]
fn namespaces_of_an_excluded_header() {
    let items = json!([
        {"kind": "module", "construct": "header", "path": ["geo/a.h"], "domain": "c", "members": [
            {"kind": "function", "path": ["f"]},
            {"kind": "namespace", "path": ["geo"], "members": [
                {"kind": "function", "path": ["geo", "area"]},
            ]},
            {"kind": "namespace", "path": ["io"]},
        ]},
        {"kind": "module", "construct": "header", "path": ["geo/b.h"], "domain": "c", "members": [
            {"kind": "function", "path": ["g"]},
        ]},
    ]);
    let pages = json!({"split": "item", "exclude": ["geo/a.h", "io"]});
    assert_eq!(
        laid_out(TestFamily, &items, &pages, false, all_stems),
        (
            [
                "api/index",
                "api/c/index",
                "api/c/geo/index",
                "api/c/geo/area",
                "api/c/geo/b.h/index",
                "api/c/geo/b.h/g",
            ]
            .map(str::to_owned)
            .to_vec(),
            Vec::new()
        )
    );
}
