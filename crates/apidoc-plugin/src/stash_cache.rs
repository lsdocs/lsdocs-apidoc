//! The extraction cache in the plugin's stash: `extract.msgpack`, the last
//! extraction with its key, read at the start of the next session.

use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::extraction::Extract;

/// The cache file, in the stash.
const FILE: &str = "extract.msgpack";

/// Where the cache is written before it is renamed into place.
const TMP: &str = "extract.msgpack.tmp";

/// The cache file's content, as read.
#[derive(Deserialize)]
struct Cached {
    key: String,
    extract: Extract,
}

/// The cache file's content, as written.
#[derive(Serialize)]
struct CachedRef<'a> {
    key: &'a str,
    extract: &'a Extract,
}

/// The extraction cached in `dir`, if it was made with `key` and no file
/// it read has changed since ([`Extract::changed`]; a deleted file has):
/// `Ok(None)` if there is none or it is stale, `Err` if it cannot be read.
pub(crate) fn load(dir: &Path, key: &str, root: &Path) -> Result<Option<Extract>, String> {
    let bytes = match std::fs::read(dir.join(FILE)) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let cached: Cached = rmp_serde::from_slice(&bytes).map_err(|e| e.to_string())?;
    if cached.key != key || cached.extract.changed(root) {
        return Ok(None);
    }
    Ok(Some(cached.extract))
}

/// Stores `extract`, made with `key`, in `dir`: written whole beside the
/// cache, then renamed over it, so a reader never sees half of one.
pub(crate) fn store(dir: &Path, key: &str, extract: &Extract) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let bytes = rmp_serde::to_vec_named(&CachedRef { key, extract }).map_err(io::Error::other)?;
    let tmp = dir.join(TMP);
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, dir.join(FILE))
}
