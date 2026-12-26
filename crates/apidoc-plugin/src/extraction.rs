//! The family's extraction: started by the first hook that needs it, run
//! on a blocking thread, kept for the session, and cached in the stash
//! ([`crate::stash_cache`]) for the next one.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use lsdocs_apidoc::Item;
use lsdocs_plugin_sdk::Context;
use lsdocs_plugin_sdk::protocol::Diagnostic;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::{mpsc, watch};

use crate::{Family, GroupDocs, stash_cache};

/// What an extractor gets besides its options: a way to report progress,
/// and whether to stop.
pub struct Run {
    progress: Option<mpsc::UnboundedSender<(String, Option<u8>)>>,
    cancelled: Arc<AtomicBool>,
}

impl Run {
    /// A run that reports nowhere and is never cancelled: for calling an
    /// extractor outside a plugin (a language package's tests).
    pub fn detached() -> Self {
        Self {
            progress: None,
            cancelled: Arc::default(),
        }
    }

    /// Reports progress to the host: what is being worked on, and the
    /// percent done if the extractor knows it (`None` is indefinite).
    /// Safe to call from the blocking thread the extraction runs on.
    pub fn progress(&self, message: &str, percentage: Option<u8>) {
        if let Some(progress) = &self.progress {
            // The receiver is gone only once the extraction is over.
            let _ = progress.send((message.to_owned(), percentage));
        }
    }

    /// Whether the plugin is shutting down: an extractor checks it between
    /// files (or long steps) and returns `Err` once it is set. What it
    /// returns then is dropped.
    pub fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

/// A file's digest: a hash of its bytes, or of the names in a directory and
/// which of them are directories.
pub(crate) type Digest = u64;

/// The digest of the file or directory at `path`; `None` if it cannot be
/// read. Hidden names in a directory are left out: an editor makes some.
pub(crate) fn digest(path: &Path) -> Option<Digest> {
    let mut hasher = DefaultHasher::new();
    if path.is_dir() {
        let mut names: Vec<_> = std::fs::read_dir(path)
            .ok()?
            .flatten()
            .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
            .map(|entry| {
                let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
                (entry.file_name(), is_dir)
            })
            .collect();
        names.sort();
        names.hash(&mut hasher);
    } else {
        std::fs::read(path).ok()?.hash(&mut hasher);
    }
    Some(hasher.finish())
}

/// An extraction's result, as the hooks and the cache keep it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct Extract {
    /// Top-level items, each naming its domain or none.
    pub items: Vec<Item>,
    /// The files read and directories listed, relative to the project
    /// directory (or absolute), each with its digest when it was read (`None`: it could not be).
    pub files: Vec<(String, Option<Digest>)>,
    /// What describes the groups.
    pub groups: Vec<GroupDocs>,
    /// Problems found.
    pub diagnostics: Vec<Diagnostic>,
}

impl Extract {
    /// Whether a file read has changed since: its bytes differ, or it was
    /// there and is gone (or the other way round). A file missing then and
    /// still missing has not changed, so it does not extract every build.
    pub fn changed(&self, root: &Path) -> bool {
        self.files
            .iter()
            .any(|(file, then)| digest(&root.join(file)) != *then)
    }
}

/// Bumped when an extraction holds more than one cached before did.
const FORMAT: u32 = 2;

/// The cache key of an extraction: the plugin's version, its settings but
/// for `pages`, and the family's own key (a toolchain's version).
pub(crate) fn cache_key(version: &str, settings: &Value, own: &str) -> String {
    let mut hasher = DefaultHasher::new();
    FORMAT.hash(&mut hasher);
    version.hash(&mut hasher);
    let mut settings = settings.clone();
    if let Some(settings) = settings.as_object_mut() {
        settings.remove("pages");
    }
    settings.to_string().hash(&mut hasher);
    own.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// The outcome of an extraction, shared by every hook waiting on it.
type Outcome = Result<Arc<Extract>, String>;

/// An extraction started, done once it holds `Some`.
type Slot = watch::Receiver<Option<Outcome>>;

/// The family's extraction for the session, held by the hooks.
pub(crate) struct Extractor<F> {
    family: Arc<F>,
    version: String,
    job: Mutex<Option<Slot>>,
    cancelled: Arc<AtomicBool>,
}

impl<F: Family> Extractor<F> {
    /// The extractor of `family`, the plugin being at `version`.
    pub fn new(family: Arc<F>, version: &str) -> Self {
        Self {
            family,
            version: version.to_owned(),
            job: Mutex::default(),
            cancelled: Arc::default(),
        }
    }

    /// Starts the extraction if it has not started, without waiting.
    pub fn start(&self, ctx: &Context) {
        let _ = self.slot(ctx);
    }

    /// The extraction, started if it has not, once it is done.
    pub async fn get(&self, ctx: &Context) -> Outcome {
        wait(self.slot(ctx)).await
    }

    /// [`Extractor::get`], extracting again if a file read has changed
    /// since (or the last extraction failed): what a new build needs.
    pub async fn refresh(&self, ctx: &Context) -> Outcome {
        let stale = match self.get(ctx).await {
            Ok(current) => {
                let root = root(ctx);
                let check = Arc::clone(&current);
                let changed = tokio::task::spawn_blocking(move || check.changed(&root))
                    .await
                    .unwrap_or(true);
                if !changed {
                    return Ok(current);
                }
                true
            }
            Err(_) if self.cancelled.load(Ordering::SeqCst) => false,
            Err(_) => true,
        };
        if !stale {
            return self.get(ctx).await;
        }
        let slot = {
            let mut job = self.job.lock().unwrap_or_else(PoisonError::into_inner);
            let slot = self.spawn(ctx, false);
            *job = Some(slot.clone());
            slot
        };
        wait(slot).await
    }

    /// Stops the extraction: the extractor sees [`Run::cancelled`], and
    /// nothing it returns is kept or stored.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    fn slot(&self, ctx: &Context) -> Slot {
        let mut job = self.job.lock().unwrap_or_else(PoisonError::into_inner);
        job.get_or_insert_with(|| self.spawn(ctx, true)).clone()
    }

    /// Runs an extraction in a task of its own, the cache first if
    /// `use_cache`.
    fn spawn(&self, ctx: &Context, use_cache: bool) -> Slot {
        let (tx, rx) = watch::channel(None);
        let job = Job {
            family: Arc::clone(&self.family),
            ctx: ctx.clone(),
            version: self.version.clone(),
            cancelled: Arc::clone(&self.cancelled),
        };
        tokio::spawn(async move {
            let outcome = job.run(use_cache).await.map(Arc::new);
            let _ = tx.send(Some(outcome));
        });
        rx
    }
}

/// The outcome of the extraction `slot` stands for, once it is there.
async fn wait(mut slot: Slot) -> Outcome {
    let done = slot
        .wait_for(Option::is_some)
        .await
        .map_err(|_| "the extraction stopped".to_owned())?;
    done.clone()
        .unwrap_or_else(|| Err("the extraction stopped".to_owned()))
}

/// The project directory, which relative paths start from.
fn root(ctx: &Context) -> PathBuf {
    ctx.project()
        .root
        .clone()
        .map(PathBuf::from)
        .unwrap_or_default()
}

/// One extraction.
struct Job<F> {
    family: Arc<F>,
    ctx: Context,
    version: String,
    cancelled: Arc<AtomicBool>,
}

impl<F: Family> Job<F> {
    async fn run(self, use_cache: bool) -> Result<Extract, String> {
        let root = root(&self.ctx);
        let settings = self.ctx.settings().clone();
        let key = cache_key(&self.version, &settings, &self.family.cache_key());
        let stash = self.ctx.stash().dir().map(Path::to_owned);
        if use_cache && let Some(dir) = stash.clone() {
            let (key, root) = (key.clone(), root.clone());
            let loaded = tokio::task::spawn_blocking(move || stash_cache::load(&dir, &key, &root))
                .await
                .unwrap_or_else(|e| Err(e.to_string()));
            match loaded {
                Ok(Some(extract)) => return Ok(extract),
                Ok(None) => {}
                Err(e) => {
                    self.ctx
                        .debug(format!("the extraction cache is unreadable: {e}"))
                        .await;
                }
            }
        }
        let (tx, mut rx) = mpsc::unbounded_channel();
        let run = Run {
            progress: Some(tx),
            cancelled: Arc::clone(&self.cancelled),
        };
        let forward = {
            let ctx = self.ctx.clone();
            tokio::spawn(async move {
                while let Some((message, percentage)) = rx.recv().await {
                    ctx.progress(message, percentage).await;
                }
            })
        };
        let family = Arc::clone(&self.family);
        let extracted = tokio::task::spawn_blocking(move || {
            let started = std::time::SystemTime::now();
            let extracted = family.extract(&settings, &root, &run)?;
            let files = extracted
                .files
                .into_iter()
                .map(|file| {
                    let path = root.join(&file);
                    // A file written while it was extracted may hold what
                    // the items do not: no digest, so it reads as changed.
                    let edited = std::fs::metadata(&path)
                        .and_then(|m| m.modified())
                        .is_ok_and(|m| m >= started);
                    let digest = if edited { None } else { digest(&path) };
                    (file, digest)
                })
                .collect();
            Ok::<_, String>(Extract {
                items: extracted.items,
                files,
                groups: extracted.groups,
                diagnostics: extracted.diagnostics,
            })
        })
        .await
        .map_err(|e| format!("the extraction stopped: {e}"));
        // Every progress report is sent before the hooks go on.
        let _ = forward.await;
        if self.cancelled.load(Ordering::SeqCst) {
            return Err("cancelled: the plugin is shutting down".to_owned());
        }
        let extract = extracted??;
        if let Some(dir) = stash {
            let cached = extract.clone();
            let stored =
                tokio::task::spawn_blocking(move || stash_cache::store(&dir, &key, &cached))
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r.map_err(|e| e.to_string()));
            if let Err(e) = stored {
                self.ctx
                    .debug(format!("cannot store the extraction cache: {e}"))
                    .await;
            }
        }
        Ok(extract)
    }
}
