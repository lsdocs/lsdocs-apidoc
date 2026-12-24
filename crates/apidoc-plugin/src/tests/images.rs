//! The images of doc comments: found in `image_root` or anywhere on disk,
//! and copied to the output if the docs do not hold them.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::Path;

use lsdocs_plugin_sdk::Setup;
use lsdocs_plugin_sdk::doctree::Node;
use lsdocs_plugin_sdk::protocol::{InitializeParams, ProjectInfo};
use lsdocs_plugin_sdk::testing::{TestRun, context_with_parsers, run};
use serde_json::{Value, json};

use super::pages_templates::project;
use super::{Fake, plugin, syntax};

/// Builds pages that place `pkg.f`, whose doc comment is `docs`, in the
/// project at `root` with its docs in `docs`.
async fn build(root: &Path, pages: &[&str], docs: &str, image_root: Option<&str>) -> TestRun {
    let mut options = json!({"items": [{"kind": "module", "path": ["pkg"], "members": [
        {"kind": "function", "path": ["pkg", "f"], "docs": docs}
    ]}]});
    if let Some(image_root) = image_root {
        options["image_root"] = json!(image_root);
    }
    let text = if pages == ["summary.md"] {
        "```{fk:auto-module} pkg\n:with-summary:\n:no-members:\n```\n"
    } else {
        "```{fk:auto-function} pkg.f\n```\n"
    };
    let documents = pages
        .iter()
        .map(|p| lsdocs_parser_markdown::myst::parse_with_syntax(p, text, &syntax(&Fake, false)).0)
        .collect();
    let plugin = plugin(Fake, "0.0.0");
    let setup = Setup::with_settings(
        InitializeParams {
            project: ProjectInfo {
                root: Some(root.to_string_lossy().into_owned()),
                source_dir: Some(root.join("docs").to_string_lossy().into_owned()),
                files: vec!["img/in docs.png".into(), "index.md".into()],
                ..ProjectInfo::default()
            },
            ..InitializeParams::default()
        },
        options,
    );
    let parsers = vec![lsdocs_parser_markdown::myst::plugin()];
    let ctx = context_with_parsers(&plugin, &setup, parsers);
    run(&plugin, &ctx, documents).await.unwrap()
}

/// The URLs of the images on the page `i`.
fn urls(run: &TestRun, i: usize) -> Vec<String> {
    let images = run.documents[i].0.descendants().filter_map(|n| match n {
        Node::Image(image) => Some(image.url.clone()),
        _ => None,
    });
    images.collect()
}

fn values(run: &TestRun, collection: &str) -> Vec<Value> {
    let entries = run.entries(collection).into_iter();
    entries.map(|e| e.value).collect()
}

fn messages(run: &TestRun) -> Vec<String> {
    let project = run.project_diagnostics.iter();
    let pages = run.documents.iter().flat_map(|(_, d)| d);
    let messages = project.chain(pages).map(|d| d.message.clone());
    messages.filter(|m| !m.contains("already placed")).collect()
}

fn files(test: &str) -> std::path::PathBuf {
    let files = [
        ("docs/img/in docs.png", "in"),
        ("art/logo.png", "logo"),
        ("art/deep/a b.png", "ab"),
    ];
    project(test, &files)
}

#[tokio::test]
async fn images_outside_the_docs_are_copied() {
    let root = files("images-copied");
    let docs = "![Logo](logo.png) and ![AB](deep/a%20b.png)";
    let run = build(&root, &["api/a.md", "b.md"], docs, Some("art")).await;
    assert!(messages(&run).is_empty(), "{:?}", messages(&run));
    let [logo, ab] = &urls(&run, 1)[..] else {
        panic!("{:?}", urls(&run, 1));
    };
    assert!(
        logo.starts_with("_images/fk/logo.") && logo.ends_with(".png"),
        "{logo}"
    );
    assert!(ab.starts_with("_images/fk/a%20b."), "{ab}");
    assert_eq!(urls(&run, 0), [format!("../{logo}"), format!("../{ab}")]);
    // Each once, and known to the link checker.
    let copied = values(&run, "files");
    assert_eq!(copied.len(), 2, "{copied:?}");
    let of = |value: &Value| value["path"].as_str().unwrap().to_owned();
    assert_eq!(
        copied.iter().map(of).collect::<Vec<_>>(),
        [ab.replace("%20", " "), logo.clone()]
    );
    let known = values(&run, "static-files");
    assert_eq!(
        known.iter().map(of).collect::<Vec<_>>(),
        copied.iter().map(of).collect::<Vec<_>>()
    );
}

#[tokio::test]
async fn images_in_the_docs_are_linked() {
    let root = files("images-in-docs");
    let run = build(
        &root,
        &["api/a.md"],
        "![In](in%20docs.png)",
        Some("docs/img"),
    )
    .await;
    assert_eq!(urls(&run, 0), ["../img/in%20docs.png"]);
    assert!(values(&run, "files").is_empty());
    assert!(messages(&run).is_empty());
}

#[tokio::test]
async fn absolute_images() {
    let root = files("images-absolute");
    let path = root
        .join("art/logo.png")
        .to_string_lossy()
        .replace('\\', "/");
    // With and without a root for the relative ones.
    for image_root in [None, Some("art/deep")] {
        let run = build(&root, &["a.md"], &format!("![Logo](<{path}>)"), image_root).await;
        assert!(messages(&run).is_empty(), "{:?}", messages(&run));
        assert!(
            urls(&run, 0)[0].starts_with("_images/fk/logo."),
            "{:?}",
            urls(&run, 0)
        );
        assert_eq!(values(&run, "files").len(), 1);
    }
    // The root may be absolute too.
    let art = root.join("art").to_string_lossy().into_owned();
    let run = build(&root, &["a.md"], "![Logo](logo.png)", Some(&art)).await;
    assert!(urls(&run, 0)[0].starts_with("_images/fk/logo."));
    // From the docs' directory, as on a page.
    let run = build(&root, &["a.md"], "![In](</img/in docs.png>)", None).await;
    assert_eq!(urls(&run, 0), ["/img/in%20docs.png"]);
}

#[tokio::test]
async fn images_left_as_written() {
    let root = files("images-left");
    let docs = "![A](https://x.org/a.png) ![B](data:image/png;base64,AA==)";
    let run = build(&root, &["a.md"], docs, Some("art")).await;
    assert_eq!(urls(&run, 0)[0], "https://x.org/a.png");
    assert!(messages(&run).is_empty(), "{:?}", messages(&run));
    // Without a root, a relative one is as on the page.
    let run = build(&root, &["a.md"], "![A](logo.png)", None).await;
    assert_eq!(urls(&run, 0), ["logo.png"]);
    // With one, one beside the page is still found.
    let run = build(&root, &["a.md"], "![A](img/in%20docs.png)", Some("art")).await;
    assert_eq!(urls(&run, 0), ["img/in%20docs.png"]);
    assert!(messages(&run).is_empty(), "{:?}", messages(&run));
}

#[tokio::test]
async fn missing_images() {
    let root = files("images-missing");
    let run = build(&root, &["a.md"], "![A](no.png)", Some("art")).await;
    assert_eq!(
        messages(&run),
        ["in a doc comment: no image `no.png` in `art` (`image_root`)"]
    );
    // The link checker need not say so again.
    assert_eq!(
        values(&run, "static-files"),
        [json!({"path": "_images/fk/no.png"})]
    );
    assert!(values(&run, "files").is_empty());
}

#[cfg(windows)]
/// The path of `file` in `root`, with `\\` as Windows writes it.
fn windows(root: &Path, file: &str) -> String {
    root.join(file).to_string_lossy().replace('/', "\\")
}

#[tokio::test]
async fn images_only_in_a_summary() {
    let root = files("images-summary");
    let docs = "![Logo](logo.png) ![A](no.png)";
    let run = build(&root, &["summary.md"], docs, Some("art")).await;
    assert!(
        urls(&run, 0)[0].starts_with("_images/fk/logo."),
        "{:?}",
        urls(&run, 0)
    );
    assert_eq!(values(&run, "files").len(), 1);
    assert_eq!(messages(&run).len(), 1, "{:?}", messages(&run));
}

#[cfg(windows)]
#[tokio::test]
async fn windows_paths() {
    let root = files("images-windows");
    let docs = format!(
        "![A](<{}>) ![B](<deep\\a b.png>)",
        windows(&root, "art/logo.png")
    );
    let run = build(&root, &["a.md"], &docs, Some("art")).await;
    let urls = urls(&run, 0);
    assert!(urls[0].starts_with("_images/fk/logo."), "{urls:?}");
    assert!(urls[1].starts_with("_images/fk/a%20b."), "{urls:?}");
}

#[tokio::test]
async fn missing_absolute_images() {
    let root = files("images-missing-absolute");
    let run = build(&root, &["a.md", "b.md"], "![A](/no/such.png)", None).await;
    // Once, where it is written.
    assert_eq!(
        messages(&run),
        ["in a doc comment: no image `/no/such.png`"]
    );
    assert_eq!(
        values(&run, "static-files"),
        [json!({"path": "_images/fk/such.png"})]
    );
}

#[tokio::test]
async fn image_names_are_safe_in_the_output() {
    let root = files("images-names");
    std::fs::write(root.join("art/UP.PNG"), "up").unwrap();
    let docs = "![A](UP.PNG) ![B](deep/) ![C](..) ![D](<./a:b*.png>)";
    let run = build(&root, &["a.md"], docs, Some("art")).await;
    let urls = urls(&run, 0);
    assert!(urls[0].starts_with("_images/fk/up."), "{urls:?}");
    assert_eq!(
        urls[1..],
        [
            "_images/fk/image",
            "_images/fk/image",
            "_images/fk/a_b_.png"
        ]
    );
    assert_eq!(messages(&run).len(), 3, "{:?}", messages(&run));
}
