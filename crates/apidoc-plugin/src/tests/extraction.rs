//! Background extraction and its cache in the stash.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};

use lsdocs_apidoc::{Item, ItemKind};
use lsdocs_plugin_sdk::doctree::plain_text;
use lsdocs_plugin_sdk::protocol::{InitializeParams, ProgressParams, ProjectInfo};
use lsdocs_plugin_sdk::testing::{TestRun, context_with_parsers, run};
use lsdocs_plugin_sdk::{BoxFuture, Context, Event, EventSink, Plugin, Setup};
use serde_json::{Value, json};

use crate::extraction::{Extract, digest};
use crate::{Extracted, Language, Run, Vocabulary, plugin, syntax};

/// A gate `extract` waits at until the test opens it.
#[derive(Default)]
struct Gate {
    started: AtomicBool,
    open: Mutex<bool>,
    opened: Condvar,
}

impl Gate {
    fn wait(&self) {
        self.started.store(true, Ordering::SeqCst);
        let mut open = self.open.lock().unwrap();
        while !*open {
            open = self.opened.wait(open).unwrap();
        }
    }

    fn open(&self) {
        *self.open.lock().unwrap() = true;
        self.opened.notify_all();
    }

    async fn started(&self) {
        while !self.started.load(Ordering::SeqCst) {
            tokio::task::yield_now().await;
        }
    }
}

/// A language whose `extract` counts its calls and makes a function
/// `pkg.<stem>` of each file its `files` setting lists, its doc comment the
/// file's text (a missing file makes none).
#[derive(Clone, Default)]
struct Counted {
    calls: Arc<AtomicUsize>,
    gate: Option<Arc<Gate>>,
    key: &'static str,
}

impl Counted {
    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl Language for Counted {
    fn domain(&self) -> &str {
        "fk"
    }
    fn name(&self) -> &str {
        "Counted"
    }
    fn code_language(&self) -> &str {
        "text"
    }
    fn vocabulary(&self) -> Vocabulary {
        super::Fake.vocabulary()
    }
    fn cache_key(&self) -> String {
        self.key.to_owned()
    }
    fn extract(&self, options: &Value, root: &Path, run: &Run) -> Result<Extracted, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if options["progress"] == true {
            run.progress("x", Some(50));
        }
        if let Some(gate) = &self.gate {
            gate.wait();
        }
        let files: Vec<String> = options["files"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|f| f.as_str().map(str::to_owned))
            .collect();
        let mut module = Item::new(ItemKind::Module, vec!["pkg".into()]);
        for file in &files {
            let Ok(text) = std::fs::read_to_string(root.join(file)) else {
                continue;
            };
            let stem = Path::new(file).file_stem().unwrap().to_string_lossy();
            let mut f = Item::new(ItemKind::Function, vec!["pkg".into(), stem.into_owned()]);
            f.docs = Some(text);
            module.members.push(f);
        }
        Ok(Extracted {
            items: vec![module],
            files,
            diagnostics: Vec::new(),
        })
    }
}

/// A fresh directory for one test: `project/` (the project) and `stash/`
/// (the plugin's stash), with the files `files` in the project.
fn workspace(test: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lsdocs-apidoc-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let path = dir.join("project").join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    std::fs::create_dir_all(dir.join("stash")).unwrap();
    dir
}

/// The setup of a session of the project in `dir` with `settings`.
fn setup(dir: &Path, settings: Value) -> Setup {
    Setup::with_settings(
        InitializeParams {
            project: ProjectInfo {
                root: Some(dir.join("project").to_string_lossy().into_owned()),
                ..ProjectInfo::default()
            },
            stash: dir.join("stash").to_string_lossy().into_owned(),
            ..InitializeParams::default()
        },
        settings,
    )
}

/// A session: the plugin for `language` and its context.
fn session(language: &Counted, dir: &Path, settings: Value) -> (Plugin, Context) {
    let plugin = plugin(language.clone(), "0.0.0");
    let setup = setup(dir, settings);
    let ctx = context_with_parsers(
        &plugin,
        &setup,
        vec![
            lsdocs_parser_markdown::myst::plugin(),
            lsdocs_parser_rst::plugin(),
        ],
    );
    (plugin, ctx)
}

/// A build of the page `guide.md` with `text`.
async fn build(plugin: &Plugin, ctx: &Context, text: &str) -> TestRun {
    let (doc, _) = lsdocs_parser_markdown::myst::parse_with_syntax(
        "guide.md",
        text,
        &syntax(&super::Fake, false),
    );
    run(plugin, ctx, vec![doc]).await.unwrap()
}

/// One build in a new session.
async fn build_once(language: &Counted, dir: &Path, settings: Value, text: &str) -> TestRun {
    let (plugin, ctx) = session(language, dir, settings);
    build(&plugin, &ctx, text).await
}

const PLACE_A: &str = "```{fk:auto-function} pkg.a\n```\n";

fn files_a() -> Value {
    json!({"files": ["src/a.fk"]})
}

/// Every warning of `run`, project and page.
fn warnings(run: &TestRun) -> Vec<String> {
    run.project_diagnostics
        .iter()
        .chain(run.documents.iter().flat_map(|(_, d)| d))
        .map(|d| d.message.clone())
        .collect()
}

#[tokio::test]
async fn hooks_wait_for_a_running_extraction() {
    let dir = workspace("wait", &[("src/a.fk", "Docs of a.")]);
    let gate = Arc::new(Gate::default());
    let language = Counted {
        gate: Some(Arc::clone(&gate)),
        ..Counted::default()
    };
    let released = Arc::new(AtomicBool::new(false));
    let opener = {
        let (gate, released) = (Arc::clone(&gate), Arc::clone(&released));
        tokio::spawn(async move {
            gate.started().await;
            released.store(true, Ordering::SeqCst);
            gate.open();
        })
    };
    let out = build_once(&language, &dir, files_a(), PLACE_A).await;
    assert!(released.load(Ordering::SeqCst));
    assert!(plain_text(&out.documents[0].0.children).contains("Docs of a."));
    opener.await.unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn no_hook_no_extraction() {
    let dir = workspace("idle", &[("src/a.fk", "Docs of a.")]);
    let language = Counted::default();
    let (plugin, ctx) = session(&language, &dir, files_a());
    let _ = plugin.capabilities_for(&setup(&dir, files_a()));
    tokio::task::yield_now().await;
    plugin.shutdown(&ctx);
    assert_eq!(language.calls(), 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn unchanged_start_loads_the_cache() {
    let dir = workspace("cached", &[("src/a.fk", "Docs of a.")]);
    let language = Counted::default();
    build_once(&language, &dir, files_a(), PLACE_A).await;
    let out = build_once(&language, &dir, files_a(), PLACE_A).await;
    assert_eq!(language.calls(), 1);
    assert!(plain_text(&out.documents[0].0.children).contains("Docs of a."));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn changed_file_extracts_again() {
    let dir = workspace("file", &[("src/a.fk", "Docs of a.")]);
    let language = Counted::default();
    build_once(&language, &dir, files_a(), PLACE_A).await;
    std::fs::write(dir.join("project/src/a.fk"), "New docs.").unwrap();
    let out = build_once(&language, &dir, files_a(), PLACE_A).await;
    assert_eq!(language.calls(), 2);
    assert!(plain_text(&out.documents[0].0.children).contains("New docs."));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn changed_setting_extracts_again() {
    let dir = workspace("setting", &[("src/a.fk", "Docs of a.")]);
    let language = Counted::default();
    build_once(&language, &dir, files_a(), PLACE_A).await;
    let settings = json!({"files": ["src/a.fk"], "private": true});
    build_once(&language, &dir, settings, PLACE_A).await;
    assert_eq!(language.calls(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn changed_cache_key_extracts_again() {
    let dir = workspace("key", &[("src/a.fk", "Docs of a.")]);
    let language = Counted {
        key: "one",
        ..Counted::default()
    };
    build_once(&language, &dir, files_a(), PLACE_A).await;
    let other = Counted {
        key: "two",
        ..language.clone()
    };
    build_once(&other, &dir, files_a(), PLACE_A).await;
    assert_eq!(language.calls(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn corrupt_cache_extracts_in_full() {
    let dir = workspace("corrupt", &[("src/a.fk", "Docs of a.")]);
    std::fs::write(dir.join("stash/extract.msgpack"), b"\xc1garbage").unwrap();
    let language = Counted::default();
    let out = build_once(&language, &dir, files_a(), PLACE_A).await;
    assert_eq!(language.calls(), 1);
    assert_eq!(warnings(&out), Vec::<String>::new());
    assert!(plain_text(&out.documents[0].0.children).contains("Docs of a."));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn deleted_file_invalidates_the_cache() {
    let dir = workspace(
        "deleted",
        &[("src/a.fk", "Docs of a."), ("src/b.fk", "Docs of b.")],
    );
    let language = Counted::default();
    let settings = json!({"files": ["src/a.fk", "src/b.fk"]});
    let place_b = "```{fk:auto-function} pkg.b\n```\n";
    build_once(&language, &dir, settings.clone(), place_b).await;
    std::fs::remove_file(dir.join("project/src/b.fk")).unwrap();
    let out = build_once(&language, &dir, settings, place_b).await;
    assert_eq!(language.calls(), 2);
    assert_eq!(
        warnings(&out),
        ["fk:auto-function: no item named \"pkg.b\""]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn generate_reextracts_after_an_edit() {
    let dir = workspace("edit", &[("src/a.fk", "Docs of a.")]);
    let language = Counted::default();
    let (plugin, ctx) = session(&language, &dir, files_a());
    build(&plugin, &ctx, PLACE_A).await;
    std::fs::write(dir.join("project/src/a.fk"), "Edited docs.").unwrap();
    let out = build(&plugin, &ctx, PLACE_A).await;
    assert_eq!(language.calls(), 2);
    assert!(plain_text(&out.documents[0].0.children).contains("Edited docs."));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn shutdown_during_extraction_stores_nothing() {
    let dir = workspace("shutdown", &[("src/a.fk", "Docs of a.")]);
    // An earlier session's cache, for other settings.
    let earlier = Counted::default();
    build_once(&earlier, &dir, json!({"files": []}), "x\n").await;
    let cache = dir.join("stash/extract.msgpack");
    let before = std::fs::read(&cache).unwrap();

    let gate = Arc::new(Gate::default());
    let language = Counted {
        gate: Some(Arc::clone(&gate)),
        ..Counted::default()
    };
    let (plugin, ctx) = session(&language, &dir, files_a());
    let plugin = Arc::new(plugin);
    let running = {
        let (plugin, ctx) = (Arc::clone(&plugin), ctx.clone());
        tokio::spawn(async move {
            let (doc, _) = lsdocs_parser_markdown::myst::parse_with_syntax(
                "guide.md",
                PLACE_A,
                &syntax(&super::Fake, false),
            );
            run(&plugin, &ctx, vec![doc]).await
        })
    };
    gate.started().await;
    plugin.shutdown(&ctx);
    gate.open();
    assert!(running.await.unwrap().is_err());
    assert_eq!(std::fs::read(&cache).unwrap(), before);
    assert!(!dir.join("stash/extract.msgpack.tmp").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Keeps every event a context sends.
#[derive(Default)]
struct Recorder(Mutex<Vec<Event>>);

impl EventSink for Recorder {
    fn send(&self, event: Event) -> BoxFuture<'_, ()> {
        self.0.lock().unwrap().push(event);
        Box::pin(async {})
    }
}

#[tokio::test]
async fn progress_reaches_the_host() {
    let dir = workspace("progress", &[("src/a.fk", "Docs of a.")]);
    let language = Counted::default();
    let plugin = plugin(language.clone(), "0.0.0");
    let recorder = Arc::new(Recorder::default());
    let settings = json!({"files": ["src/a.fk"], "progress": true});
    let ctx = Context::new(
        Arc::clone(&recorder) as Arc<dyn EventSink>,
        &setup(&dir, settings),
    );
    run(&plugin, &ctx, Vec::new()).await.unwrap();
    let events = recorder.0.lock().unwrap().clone();
    assert!(
        events.contains(&Event::Progress(ProgressParams {
            message: "x".into(),
            percentage: Some(50),
        })),
        "{events:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A directory an extractor listed has changed when the names in it have,
/// not when a file in it has.
#[test]
fn directory_is_its_list_of_names() {
    let dir = workspace("listing", &[("src/a.fk", "a"), ("src/in/b.fk", "b")]);
    let src = dir.join("project/src");
    let extract = Extract {
        files: vec![("src".into(), digest(&src))],
        ..Extract::default()
    };
    let changed = || extract.changed(&dir.join("project"));
    assert!(digest(&src).is_some());
    assert!(!changed());
    std::fs::write(src.join("a.fk"), "other").unwrap();
    std::fs::write(src.join("in/c.fk"), "c").unwrap();
    std::fs::write(src.join(".a.fk.swp"), "").unwrap();
    assert!(!changed());
    std::fs::write(src.join("d.fk"), "d").unwrap();
    assert!(changed());
    std::fs::remove_file(src.join("d.fk")).unwrap();
    assert!(!changed());
    std::fs::remove_dir_all(src.join("in")).unwrap();
    assert!(changed());
    // A file in place of the directory.
    std::fs::write(src.join("in"), "").unwrap();
    assert!(changed());
    std::fs::remove_dir_all(&dir).unwrap();
}
