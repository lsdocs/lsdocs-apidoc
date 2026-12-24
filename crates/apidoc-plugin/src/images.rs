//! The images of doc comments. A relative one is in the directory the
//! `image_root` setting names; any may be an absolute path. One that the
//! docs do not hold is copied to the output.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use lsdocs_plugin_sdk::Context;
use lsdocs_plugin_sdk::doctree::{Directive, Node, Text};
use lsdocs_plugin_sdk::links::{UrlTarget, percent_decode, resolve_url};
use lsdocs_plugin_sdk::relative_path;

use crate::Options;
use crate::render::origin_path;
use crate::syntax::normalise;

/// The output directory of copied images.
const DIR: &str = "_images";

/// The directives that show the image their argument names, for a parser
/// or plugin that leaves them to a later one.
const DIRECTIVES: [&str; 2] = ["image", "figure"];

/// What to do with the images of one domain's doc comments.
#[derive(Clone)]
pub(crate) struct Images {
    /// `image_root` as set, and as a path.
    root: Option<(String, PathBuf)>,
    /// Those to copy: in `generate`, which writes them and reads every doc
    /// comment first. One only read later would show their text instead.
    found: Option<Arc<Mutex<Found>>>,
}

/// The images found.
#[derive(Debug, Default)]
pub(crate) struct Found {
    /// Those to copy: their paths in the output, and content.
    pub copied: BTreeMap<String, Vec<u8>>,
    /// The output paths of the copied and the missing, which are reported.
    pub known: BTreeSet<String>,
    /// The output paths of the files read.
    read: BTreeMap<String, String>,
    /// The files looked for.
    pub files: BTreeSet<String>,
}

/// What an image's URL becomes.
enum Outcome {
    /// It stays.
    Kept,
    Url(String),
    /// It is not found; the message says so.
    Missing(String, String),
    /// It would have to be copied, too late.
    Late,
}

impl Images {
    pub fn new(options: &Options, ctx: &Context) -> Self {
        let root = options.image_root.as_ref().map(|root| {
            let path = origin_path(ctx.project().root.as_deref(), root);
            (root.clone(), PathBuf::from(path))
        });
        Self { root, found: None }
    }

    /// These, copying what they find.
    pub fn copying(self) -> Self {
        Self {
            found: Some(Arc::default()),
            ..self
        }
    }

    /// Takes what was found so far.
    pub fn take(&self) -> Found {
        let found = self.found.as_ref();
        found
            .map(|f| std::mem::take(&mut *f.lock().unwrap_or_else(PoisonError::into_inner)))
            .unwrap_or_default()
    }

    /// Makes the images in `nodes`, a doc comment of `domain` shown on
    /// `page`, point at their files; `problem` is told of each that is
    /// missing, with its node.
    pub fn place(
        &self,
        nodes: &mut [Node],
        domain: &str,
        page: &str,
        ctx: &Context,
        problem: &mut dyn FnMut(&Node, String),
    ) {
        for node in nodes {
            let url = match node {
                Node::Image(image) => Some(&image.url),
                Node::Directive(Directive { name, argument, .. })
                    if DIRECTIVES.contains(&name.as_str()) =>
                {
                    argument.as_ref()
                }
                _ => None,
            };
            let outcome = url.map_or(Outcome::Kept, |url| self.look_up(url, domain, page, ctx));
            let new = match outcome {
                Outcome::Kept => None,
                Outcome::Url(url) => Some(url),
                Outcome::Missing(url, message) => {
                    problem(node, message);
                    Some(url)
                }
                Outcome::Late => {
                    if let Node::Image(image) = node {
                        *node = Node::Text(Text {
                            span: image.span,
                            value: std::mem::take(&mut image.alt),
                        });
                    }
                    continue;
                }
            };
            match (node, new) {
                (Node::Image(image), Some(url)) => image.url = url,
                (Node::Directive(directive), Some(url)) => directive.argument = Some(url),
                (node, _) => {
                    if let Some(children) = node.children_mut() {
                        self.place(children, domain, page, ctx, problem);
                    }
                }
            }
        }
    }

    fn look_up(&self, url: &str, domain: &str, page: &str, ctx: &Context) -> Outcome {
        let project = ctx.project();
        let in_docs = |path: &str| project.files.iter().any(|f| f == path);
        // A parser encodes the `\` of a Windows path.
        let decoded = percent_decode(url).replace('\\', "/");
        let path = if has_drive(&decoded) {
            decoded
        } else {
            match resolve_url(url, page) {
                // Of the docs, as on a page.
                UrlTarget::Internal {
                    path: Some(path), ..
                } if in_docs(&path) && (self.root.is_none() || url.starts_with('/')) => {
                    return Outcome::Kept;
                }
                UrlTarget::External | UrlTarget::Internal { path: None, .. } => {
                    return Outcome::Kept;
                }
                _ => {
                    let path = url.split(['?', '#']).next().unwrap_or_default();
                    percent_decode(path).replace('\\', "/")
                }
            }
        };
        let absolute = has_drive(&path) || path.starts_with('/');
        let file = match &self.root {
            _ if absolute => PathBuf::from(&path),
            Some((_, root)) => root.join(&path),
            None => return Outcome::Kept,
        };
        let name = safe_name(path.rsplit('/').next().unwrap_or_default());
        let key = file.to_string_lossy().into_owned();
        if let Some(found) = &self.found {
            let mut found = found.lock().unwrap_or_else(PoisonError::into_inner);
            found.files.insert(key.clone());
        }
        // One of the docs is copied with them.
        let source_dir = project.source_dir.as_deref().map(normalise);
        let inside = source_dir.and_then(|dir| {
            Some(
                normalise(&key)
                    .strip_prefix(&dir)?
                    .strip_prefix('/')?
                    .to_owned(),
            )
        });
        if let Some(inside) = inside.filter(|path| in_docs(path)) {
            return Outcome::Url(encode(&relative_path(page, &inside)));
        }
        let Some(found) = &self.found else {
            return Outcome::Late;
        };
        let mut found = found.lock().unwrap_or_else(PoisonError::into_inner);
        let known = found.read.get(&key).cloned();
        let to = known.or_else(|| {
            let content = std::fs::read(&file).ok()?;
            let to = format!("{DIR}/{domain}/{}", hashed(&name, &content));
            found.known.insert(to.clone());
            found.copied.insert(to.clone(), content);
            found.read.insert(key, to.clone());
            Some(to)
        });
        if let Some(to) = to {
            return Outcome::Url(encode(&relative_path(page, &to)));
        }
        // Else it may be beside the page.
        let beside = matches!(resolve_url(url, page),
            UrlTarget::Internal { path: Some(path), .. } if in_docs(&path));
        if beside {
            return Outcome::Kept;
        }
        let to = format!("{DIR}/{domain}/{name}");
        let url = encode(&relative_path(page, &to));
        found.known.insert(to);
        let message = match &self.root {
            Some((root, _)) if !absolute => {
                format!("no image `{path}` in `{root}` (`image_root`)")
            }
            _ => format!("no image `{path}`"),
        };
        Outcome::Missing(url, message)
    }
}

/// `name` as a file name every system takes, and that is the same on those
/// that ignore case.
fn safe_name(name: &str) -> String {
    let name = name.trim_end_matches(['.', ' ']);
    if name.is_empty() {
        return "image".to_owned();
    }
    let safe = name.chars().map(|c| match c {
        ':' | '*' | '"' | '<' | '>' | '|' | '?' => '_',
        c if c.is_control() => '_',
        c => c,
    });
    safe.collect::<String>().to_lowercase()
}

/// Whether `path` starts with a Windows drive, which a URL's scheme (of
/// more letters) is not.
fn has_drive(path: &str) -> bool {
    let mut chars = path.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.next() == Some(':')
        && matches!(chars.next(), Some('/' | '\\'))
}

/// `name` with a hash of `content`: images of one name do not clash, and a
/// changed one is not taken from a browser's cache.
fn hashed(name: &str, content: &[u8]) -> String {
    // FNV-1a, the same on every machine and in every build.
    let hash = content
        .iter()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
        });
    match name.rsplit_once('.') {
        Some((stem, extension)) => format!("{stem}.{hash:016x}.{extension}"),
        None => format!("{name}.{hash:016x}"),
    }
}

/// `path` as a URL.
fn encode(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for c in path.chars() {
        match c {
            '%' | ' ' | '#' | '?' => out.push_str(&format!("%{:02X}", u32::from(c))),
            _ => out.push(c),
        }
    }
    out
}
