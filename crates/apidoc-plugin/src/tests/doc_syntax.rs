//! Doc comment syntax by the item's file: entries, plugin-wide, default.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::sync::{Arc, Mutex};

use lsdocs_apidoc::DocStyle;
use lsdocs_plugin_sdk::doctree::Node;
use lsdocs_plugin_sdk::protocol::{HostParseParams, InitializeParams, ParseResult};
use lsdocs_plugin_sdk::testing::{context_with_parsers, run};
use lsdocs_plugin_sdk::{BoxFuture, Context, Event, EventSink, Setup};
use serde_json::{Value, json};

use super::{Fake, plugin, syntax};
use crate::syntax::{Entries, FileSyntax, normalise, read_entries};

fn entries(value: Value) -> Entries {
    read_entries(&json!({ "paths": value }), "paths").unwrap()
}

fn resolve(entries: &Entries, file: Option<&str>) -> FileSyntax {
    entries.resolve(file, (None, None), ("md", DocStyle::Plain))
}

fn syntax_of(format: &str, style: DocStyle) -> FileSyntax {
    FileSyntax {
        format: format.to_owned(),
        style,
    }
}

#[test]
fn longest_entry_wins() {
    let e = entries(json!([
        {"path": "src/pkg", "doc_format": "rst"},
        {"path": "src/pkg/legacy", "doc_style": "numpy"},
    ]));
    assert_eq!(
        resolve(&e, Some("src/pkg/legacy/a.py")),
        syntax_of("rst", DocStyle::Numpy)
    );
    assert_eq!(
        resolve(&e, Some("src/pkg/a.py")),
        syntax_of("rst", DocStyle::Plain)
    );
    // A path only holds what is under it, not a sibling with its prefix.
    assert_eq!(
        resolve(&e, Some("src/pkgs/a.py")),
        syntax_of("md", DocStyle::Plain)
    );
}

#[test]
fn each_key_resolves_on_its_own() {
    let e = entries(json!([
        {"path": "src", "doc_style": "google"},
        {"path": "src/inner", "doc_format": "rst"},
    ]));
    let found = e.resolve(
        Some("src/inner/a.py"),
        (Some("md"), Some(DocStyle::Sphinx)),
        ("md", DocStyle::Plain),
    );
    assert_eq!(found, syntax_of("rst", DocStyle::Google));
}

#[test]
fn an_extractor_can_ask_for_the_format() {
    let of = |options: Value, file: &str| crate::DocFormats::read(&options, &Fake).of(file);
    let paths = json!([{"path": "src/a", "doc_format": "txt"}, "src/b"]);
    assert_eq!(of(json!({"paths": paths}), "src/a/x.py"), "txt");
    assert_eq!(of(json!({"paths": paths}), "src/b/x.py"), "md");
    let options = json!({"paths": paths, "doc_format": "rst"});
    assert_eq!(of(options.clone(), "src/a/x.py"), "txt");
    assert_eq!(of(options, "src/b/x.py"), "rst");
}

#[test]
fn plugin_wide_then_default() {
    let e = entries(json!(["src"]));
    assert_eq!(
        e.resolve(
            Some("src/a.py"),
            (Some("rst"), None),
            ("md", DocStyle::Tags)
        ),
        syntax_of("rst", DocStyle::Tags)
    );
    assert_eq!(
        e.resolve(Some("src/a.py"), (None, None), ("md", DocStyle::Tags)),
        syntax_of("md", DocStyle::Tags)
    );
}

#[test]
fn location_paths_are_normalised() {
    let e = entries(json!([{"path": "src/pkg/", "doc_format": "rst"}]));
    for file in [".\\src\\pkg\\a.py", "./src/pkg/../pkg/a.py"] {
        assert_eq!(resolve(&e, Some(file)).format, "rst", "{file}");
    }
    assert_eq!(normalise("./a//b/../c/"), "a/c");
    assert_eq!(normalise("."), "");
}

#[test]
fn unknown_style_is_a_settings_error() {
    for style in ["auto", "googel", "headings"] {
        let err = read_entries(
            &json!({"paths": [{"path": "src/pkg", "doc_style": style}]}),
            "paths",
        )
        .unwrap_err();
        assert!(err.contains("`src/pkg`") && err.contains(style), "{err}");
    }
    // At setup, as the settings load; the plugin-wide one too.
    let dir = std::env::temp_dir().join(format!("lsdocs-apidoc-style-{}", std::process::id()));
    let settings = dir.join("lsdocs/fk/settings.toml");
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    let params = InitializeParams {
        config: lsdocs_plugin_sdk::protocol::ConfigInfo {
            dir: dir.to_string_lossy().into_owned(),
            name: "fk".into(),
        },
        ..InitializeParams::default()
    };
    let mut errors = Vec::new();
    for text in [
        "doc_style = \"auto\"\n",
        "paths = [{ path = \"src\", doc_style = \"auto\" }]\n",
        "doc_style = \"headings\"\n",
    ] {
        std::fs::write(&settings, text).unwrap();
        errors.push(plugin(PathsFake, "0.0.0").setup(&params).unwrap_err());
    }
    let _ = std::fs::remove_dir_all(&dir);
    for err in errors {
        assert!(err.contains("auto") || err.contains("headings"), "{err}");
    }
}

/// [`Fake`], declaring the `paths` setting.
#[derive(Clone, Copy)]
struct PathsFake;

impl crate::Language for PathsFake {
    fn domain(&self) -> &str {
        "fk"
    }
    fn name(&self) -> &str {
        "Fake"
    }
    fn code_language(&self) -> &str {
        "text"
    }
    fn vocabulary(&self) -> crate::Vocabulary {
        Fake.vocabulary()
    }
    fn settings(&self) -> &[(&str, lsdocs_plugin_sdk::config::Kind)] {
        &[
            ("paths", lsdocs_plugin_sdk::config::Kind::Array),
            ("items", lsdocs_plugin_sdk::config::Kind::Any),
        ]
    }
    fn extract(
        &self,
        options: &Value,
        root: &std::path::Path,
        run: &crate::Run,
    ) -> Result<crate::Extracted, String> {
        crate::Language::extract(&Fake, options, root, run)
    }
}

/// Answers `host/parse` as `inner` does, keeping each call's extension.
struct Recording {
    inner: Context,
    calls: Arc<Mutex<Vec<String>>>,
}

impl EventSink for Recording {
    fn send(&self, _event: Event) -> BoxFuture<'_, ()> {
        Box::pin(async {})
    }

    fn parse(&self, params: HostParseParams) -> BoxFuture<'_, Result<ParseResult, String>> {
        self.calls.lock().unwrap().push(params.extension.clone());
        Box::pin(async move {
            self.inner
                .host_parse(params)
                .await
                .map_err(|e| e.to_string())
        })
    }
}

/// Builds the rst page `a.rst` with `settings`, keeping the extensions of
/// the parser calls.
async fn build_rst(
    text: &str,
    settings: Value,
) -> (lsdocs_plugin_sdk::doctree::Document, Vec<String>) {
    let plugin = plugin(PathsFake, "0.0.0");
    let setup = Setup::with_settings(InitializeParams::default(), settings);
    let inner = context_with_parsers(
        &plugin,
        &setup,
        vec![
            lsdocs_parser_markdown::myst::plugin(),
            lsdocs_parser_rst::plugin(),
        ],
    );
    let calls = Arc::new(Mutex::new(Vec::new()));
    let ctx = Context::new(
        Arc::new(Recording {
            inner,
            calls: Arc::clone(&calls),
        }),
        &setup,
    );
    let (doc, diagnostics) = lsdocs_parser_rst::parse("a.rst", text, None, &syntax(&Fake, false));
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let mut out = run(&plugin, &ctx, vec![doc]).await.unwrap();
    let (doc, diagnostics) = out.documents.remove(0);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let calls = calls.lock().unwrap().clone();
    (doc, calls)
}

fn item_in(file: Option<&str>, docs: &str) -> Value {
    let mut f = json!({"kind": "function", "path": ["pkg", "f"], "docs": docs});
    if let Some(file) = file {
        f["location"] = json!({"file": file, "line": 1});
    }
    json!([{"kind": "module", "path": ["pkg"], "members": [f]}])
}

const PLACE_F: &str = ".. fk:auto-function:: pkg.f\n";

#[tokio::test]
async fn rst_page_places_markdown_docs() {
    let (doc, calls) = build_rst(
        PLACE_F,
        json!({
            "items": item_in(Some("src/md/f.fk"), "See [the site](https://example.com)."),
            "doc_format": "rst",
            "paths": [{"path": "src/md", "doc_format": "md"}],
        }),
    )
    .await;
    assert_eq!(calls, ["md"]);
    assert!(
        doc.descendants()
            .any(|n| matches!(n, Node::Link(l) if l.url == "https://example.com")),
        "{doc:#?}"
    );
}

#[tokio::test]
async fn item_without_location_takes_plugin_wide() {
    let (_, calls) = build_rst(
        PLACE_F,
        json!({
            "items": item_in(None, "Some *text*."),
            "doc_format": "rst",
            "paths": [{"path": "src/md", "doc_format": "md"}],
        }),
    )
    .await;
    assert_eq!(calls, ["rst"]);
}

#[test]
fn drive_letter_case_does_not_matter() {
    assert_eq!(
        crate::syntax::file_key(Some("C:/proj"), "c:\\proj\\src\\a.fk"),
        "src/a.fk"
    );
}
