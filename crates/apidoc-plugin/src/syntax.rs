//! The syntax of doc comments by the file they are written in: the
//! `doc_format` and `doc_style` of the entry (a `paths` entry, say) with
//! the longest path holding the file, else the plugin-wide setting, else
//! the language's default. Each key resolves on its own.

use lsdocs_apidoc::DocStyle;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The doc comment syntax of a file: the extension of the parser for its
/// markup, and its docstring convention.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct FileSyntax {
    /// The parser's extension: `md`, `rst`.
    pub format: String,
    /// The docstring convention.
    pub style: DocStyle,
}

impl FileSyntax {
    /// This syntax with `preset` picked: its style, and the markup that
    /// style is written in, if it is always the same one.
    pub fn with_preset(&self, preset: DocStyle) -> Self {
        let format = match preset {
            DocStyle::Sphinx => Some("rst"),
            DocStyle::Doxygen | DocStyle::Jsdoc => Some("md"),
            DocStyle::Plain | DocStyle::Google | DocStyle::Numpy => None,
        };
        Self {
            format: format.map_or_else(|| self.format.clone(), str::to_owned),
            style: preset,
        }
    }
}

/// The style named `name`; an error says which there are.
pub(crate) fn style_named(name: &str) -> Result<DocStyle, String> {
    serde_json::from_value(Value::from(name)).map_err(|_| format!("`{name}` (one of {STYLES})"))
}

/// One entry's path and the syntax keys it sets.
#[derive(Debug, Clone)]
struct Entry {
    path: String,
    format: Option<String>,
    style: Option<DocStyle>,
}

/// The entries of a language's entries setting (`paths`, `crates`), as far
/// as doc comment syntax goes.
#[derive(Debug, Clone, Default)]
pub(crate) struct Entries(Vec<Entry>);

/// The style names, for messages.
const STYLES: &str = "`plain`, `google`, `numpy`, `sphinx`, `doxygen`, `jsdoc`";

/// The entries of the setting `option` in `options`: a string entry is a
/// path; a table entry gives `path`, and may give `doc_format` and
/// `doc_style`. Other fields (the language's own) are left alone, and so
/// are entries without a path. An unknown `doc_style` is an error naming
/// the entry.
pub(crate) fn read_entries(options: &Value, option: &str) -> Result<Entries, String> {
    let mut out = Vec::new();
    for value in options
        .get(option)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        match value {
            Value::String(path) => out.push(Entry {
                path: normalise(path),
                format: None,
                style: None,
            }),
            Value::Object(table) => {
                let Some(path) = table.get("path").and_then(Value::as_str) else {
                    continue;
                };
                let style = match table.get("doc_style") {
                    None => None,
                    Some(v) => Some(serde_json::from_value(v.clone()).map_err(|_| {
                        let shown = v.as_str().map_or_else(|| v.to_string(), str::to_owned);
                        format!(
                            "`{option}` entry `{path}`: unknown `doc_style` `{shown}` (one of {STYLES})"
                        )
                    })?),
                };
                out.push(Entry {
                    path: normalise(path),
                    format: table
                        .get("doc_format")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    style,
                });
            }
            _ => {}
        }
    }
    // Longest first: the innermost entry holding a file is found first.
    out.sort_by_key(|e| std::cmp::Reverse(e.path.len()));
    Ok(Entries(out))
}

impl Entries {
    /// The syntax of the doc comments in `file` (relative to the project
    /// directory; `None` if unknown): each key from the longest entry path
    /// holding the file that sets it, else `plugin` (the plugin-wide
    /// settings), else `default` (the language's).
    pub fn resolve(
        &self,
        file: Option<&str>,
        plugin: (Option<&str>, Option<DocStyle>),
        default: (&str, DocStyle),
    ) -> FileSyntax {
        let file = file.map(normalise);
        let holding: Vec<&Entry> = match &file {
            Some(file) => self.0.iter().filter(|e| holds(&e.path, file)).collect(),
            None => Vec::new(),
        };
        FileSyntax {
            format: holding
                .iter()
                .find_map(|e| e.format.clone())
                .or_else(|| plugin.0.map(str::to_owned))
                .unwrap_or_else(|| default.0.to_owned()),
            style: holding
                .iter()
                .find_map(|e| e.style)
                .or(plugin.1)
                .unwrap_or(default.1),
        }
    }
}

/// Whether the entry path `entry` holds `file`: it is the file, or a
/// directory the file is under. Both are normalised.
fn holds(entry: &str, file: &str) -> bool {
    entry.is_empty()
        || file == entry
        || file
            .strip_prefix(entry)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// `path` with `/` separators, without `.` segments, empty segments or a
/// trailing `/`, and with each `..` folded into the segment before it.
pub(crate) fn normalise(path: &str) -> String {
    let mut path = path.replace('\\', "/");
    // A Windows drive letter in either case is the same drive.
    if path.as_bytes().get(1) == Some(&b':') && path.as_bytes()[0].is_ascii_alphabetic() {
        path[..1].make_ascii_lowercase();
    }
    let absolute = path.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|p| *p != "..") => {
                parts.pop();
            }
            ".." if absolute => {}
            part => parts.push(part),
        }
    }
    let joined = parts.join("/");
    if absolute {
        format!("/{joined}")
    } else {
        joined
    }
}

/// The key of `file` in [`crate::State::syntax`]: normalised, and relative
/// to the project directory `root` when it is under it.
pub(crate) fn file_key(root: Option<&str>, file: &str) -> String {
    let file = normalise(file);
    if let Some(root) = root.map(normalise).filter(|r| !r.is_empty())
        && let Some(rest) = file.strip_prefix(&root)
        && let Some(rest) = rest.strip_prefix('/')
    {
        return rest.to_owned();
    }
    file
}
