//! Doc comment sections: the structure docstring conventions put in a doc
//! comment (parameters, return value, exceptions, examples), split out of
//! its text. The pieces stay in the comment's markup (Markdown,
//! reStructuredText, ...); rendering them is the caller's job.
//!
//! ```
//! use lsdocs_apidoc::docstring::{parse, DocStyle};
//!
//! let docs = parse("Add two numbers.\n\nArgs:\n    a (int): The first.\n    b: The second.\n\nReturns:\n    int: The sum.\n", DocStyle::Google);
//! assert_eq!(docs.body, "Add two numbers.");
//! assert_eq!(docs.params[0].name.as_deref(), Some("a"));
//! assert_eq!(docs.params[0].ty.as_deref(), Some("int"));
//! assert_eq!(docs.returns.unwrap().text, "The sum.");
//! ```

mod copies;
mod tags;

pub use copies::{CopyTag, Part, copied, copy_tags};

use crate::model::DocSpan;
use serde::{Deserialize, Serialize};

/// The docstring convention a comment follows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocStyle {
    /// No sections: all of it is the body (the default), its headings
    /// included.
    #[default]
    Plain,
    /// Google style: `Args:`, `Returns:`, ... with indented entries.
    Google,
    /// NumPy style: `Parameters` underlined with `----`.
    Numpy,
    /// Sphinx field lists: `:param x:`, `:returns:`, `:raises E:`.
    Sphinx,
    /// Doxygen commands (`\param x` or `@param x`). A command's text ends
    /// at a blank line; what follows is body text again.
    Doxygen,
    /// JSDoc and TSDoc block tags (`@param x`). A tag's text ends at the
    /// next tag.
    Jsdoc,
}

impl DocStyle {
    /// The name parsers know this style's markup by (`dialect_preset` of a
    /// fragment), if it has some of its own.
    pub fn dialect_preset(self) -> Option<&'static str> {
        match self {
            Self::Doxygen => Some("doxygen"),
            Self::Jsdoc => Some("jsdoc"),
            Self::Plain | Self::Google | Self::Numpy | Self::Sphinx => None,
        }
    }
}

/// Whether a flag is off, to leave it out.
fn is_false(flag: &bool) -> bool {
    !flag
}

/// One documented parameter, exception, return value and the like.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The name (a parameter's), if it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The type, if the comment gives one (an exception's type is here).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ty: Option<String>,
    /// The description, in the comment's markup.
    #[serde(default)]
    pub text: String,
    /// Which way a parameter passes data: `in`, `out` or `in, out`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<String>,
    /// Whether it may be left out.
    #[serde(default, skip_serializing_if = "is_false")]
    pub optional: bool,
    /// Its default value, as written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
}

/// An example.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Example {
    /// Its title, if it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The example: in the comment's markup, or code.
    pub text: String,
    /// Whether all of the text is code, in the source's language.
    #[serde(default, skip_serializing_if = "is_false")]
    pub code: bool,
}

/// A doc comment split into its parts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Docs {
    /// The text outside every section: the summary and description.
    pub body: String,
    /// The body's parts in order, when sections stood between its lines:
    /// each is consecutive lines of the comment, as [`locate`] needs. The
    /// body is these with blank lines between them. Empty for one part.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub body_parts: Vec<String>,
    /// Parameters.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<Entry>,
    /// Generic or template parameters (`@tparam`, `@typeParam`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub type_params: Vec<Entry>,
    /// The return value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returns: Option<Entry>,
    /// Single return values and what each means (`\retval`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub return_values: Vec<Entry>,
    /// What a generator yields.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yields: Option<Entry>,
    /// Exceptions or errors raised, by type.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub raises: Vec<Entry>,
    /// Attributes (of a class) documented in its comment.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attributes: Vec<Entry>,
    /// Examples.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub examples: Vec<Example>,
    /// Related items: each a name ([`is_name`]), a URL ([`is_url`]) or
    /// text in the comment's markup.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub see_also: Vec<String>,
    /// The lines of the comment that each of `see_also` is somewhere in: the
    /// first, counted from 0, and the one after the last. For
    /// [`Locator::locate_related`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub see_also_lines: Vec<(usize, usize)>,
    /// The default value of the item itself (`@defaultValue`), in the
    /// comment's markup.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    /// Why it is deprecated (empty if the comment says only that it is).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deprecated: Option<String>,
    /// The version it appeared in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    /// Other sections (`Notes`, `Warning`, ...), with their titles.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<(String, String)>,
}

/// Splits a doc comment (comment markers already removed) into its parts.
/// Its markup has fenced code blocks, as Markdown does; for one without,
/// see [`parse_in`].
pub fn parse(text: &str, style: DocStyle) -> Docs {
    parse_in(text, style, true)
}

/// [`parse`], where `fences` is whether the comment's markup has fenced
/// code blocks (in reStructuredText, `~~~` underlines a heading). Tags in
/// code are text.
pub fn parse_in(text: &str, style: DocStyle, fences: bool) -> Docs {
    let text = dedent(text);
    match style {
        DocStyle::Google => google(&text),
        DocStyle::Numpy => numpy(&text),
        DocStyle::Sphinx => sphinx(&text),
        DocStyle::Doxygen | DocStyle::Jsdoc => tags::parse(&text, style, fences),
        DocStyle::Plain => Docs {
            body: text.trim().to_owned(),
            ..Docs::default()
        },
    }
}

/// Takes the group tags out of a doc comment: its text with each tag's
/// line blanked (as many spaces as it has bytes, so what is left stays at
/// its offsets), and the groups they name, each once.
///
/// A tag is alone on its line. It is `:group: name` on an unindented line,
/// and in the styles with tags ([`DocStyle::Doxygen`], [`DocStyle::Jsdoc`])
/// `@group name` or `\group name`, or `@ingroup a b` or `\ingroup a b` for
/// several groups. One in a code block is text: a fenced one (`fences` is
/// whether the markup has those), and for Doxygen a `\code` or `\verbatim`.
pub fn take_groups(text: &str, style: DocStyle, fences: bool) -> (String, Vec<String>) {
    let shared = shared_indent(text);
    let mut out = String::with_capacity(text.len());
    let mut names: Vec<String> = Vec::new();
    let mut code = CodeBlocks::new(style, fences);
    for (i, line) in text.split_inclusive('\n').enumerate() {
        let content = line.trim_end_matches(['\n', '\r']);
        let trimmed = content.trim_start();
        if code.holds(content) {
            out.push_str(line);
            continue;
        }
        let indent = content.len() - trimmed.len();
        let unindented = i == 0 || indent <= shared;
        let found = (has_tags(style) || unindented)
            .then(|| group_tag(trimmed, style))
            .flatten();
        let Some(found) = found else {
            // Another tag's line may open a code block, as `parse` reads it.
            if let Some(rest) = tags::text_after_tag(content, style) {
                code.holds(rest);
            }
            out.push_str(line);
            continue;
        };
        for name in found {
            if !names.iter().any(|n| n == name) {
                names.push(name.to_owned());
            }
        }
        out.push_str(&" ".repeat(content.len()));
        out.push_str(&line[content.len()..]);
    }
    (out, names)
}

fn has_tags(style: DocStyle) -> bool {
    matches!(style, DocStyle::Doxygen | DocStyle::Jsdoc)
}

/// The groups the tag `line` is names; `None` if it is no group tag.
fn group_tag(line: &str, style: DocStyle) -> Option<Vec<&str>> {
    let value = |tag: &str| {
        let rest = line.strip_prefix(tag)?;
        (rest.is_empty() || rest.starts_with(char::is_whitespace)).then(|| rest.trim())
    };
    let one = |name| {
        if str::is_empty(name) {
            Vec::new()
        } else {
            vec![name]
        }
    };
    if !has_tags(style) {
        return value(":group:").map(one);
    }
    if let Some(name) = value("@group").or_else(|| value("\\group")) {
        return Some(one(name));
    }
    value("@ingroup")
        .or_else(|| value("\\ingroup"))
        .map(|names| names.split_whitespace().collect())
}

/// The indentation all lines of `text` but the first share.
fn shared_indent(text: &str) -> usize {
    text.lines()
        .skip(1)
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start().len())
        .min()
        .unwrap_or(0)
}

/// `text` without the indentation all its lines (but the first) share:
/// Python docstrings indent every line after the first.
fn dedent(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let indent = shared_indent(text);
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    for (i, line) in lines.iter().enumerate() {
        if i == 0 {
            out.push(line.trim_start().to_owned());
        } else {
            out.push(line.get(indent..).unwrap_or(line.trim_start()).to_owned());
        }
    }
    out.join("\n")
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// Joins the lines of a block, dedented, trimmed.
fn block(lines: &[&str]) -> String {
    let indent = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| indent_of(l))
        .min()
        .unwrap_or(0);
    lines
        .iter()
        .map(|l| l.get(indent..).unwrap_or(l.trim_start()))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

/// What a section title (Google or NumPy) is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    Params,
    TypeParams,
    Returns,
    Yields,
    Raises,
    Attributes,
    Examples,
    SeeAlso,
    Other,
}

fn google_section(title: &str) -> Option<Section> {
    Some(match title.trim().to_lowercase().as_str() {
        "args" | "arguments" | "parameters" | "params" | "keyword args" | "keyword arguments"
        | "other parameters" => Section::Params,
        "type parameters" => Section::TypeParams,
        "returns" | "return" => Section::Returns,
        "yields" | "yield" => Section::Yields,
        "raises" | "raise" | "exceptions" | "throws" => Section::Raises,
        "attributes" => Section::Attributes,
        "example" | "examples" => Section::Examples,
        "see also" => Section::SeeAlso,
        "note" | "notes" | "warning" | "warnings" | "todo" | "references" | "methods" | "warns"
        | "caution" | "tip" | "hint" | "important" | "attention" | "danger" | "error" => {
            Section::Other
        }
        _ => return None,
    })
}

fn numpy_section(title: &str) -> Option<Section> {
    google_section(title)
}

fn is_underline(line: &str) -> bool {
    line.len() >= 3 && line.chars().all(|c| c == '-')
}

/// Adds a section to `docs`: its `entries`, or else the text of its `lines`,
/// the first of which has the number `start`.
fn add_section(
    docs: &mut Docs,
    kind: Section,
    title: &str,
    entries: Vec<Entry>,
    (lines, start): (&[&str], usize),
) {
    let text = block(lines);
    match kind {
        Section::Params => docs.params.extend(entries),
        Section::TypeParams => docs.type_params.extend(entries),
        Section::Attributes => docs.attributes.extend(entries),
        Section::Raises => docs.raises.extend(entries),
        Section::Returns => docs.returns = merge_return(entries, text),
        Section::Yields => docs.yields = merge_return(entries, text),
        Section::Examples => docs.examples.push(Example {
            text,
            ..Example::default()
        }),
        Section::SeeAlso => {
            for (number, line) in (start..).zip(lines) {
                let related = line.split(',').map(|s| match s.trim() {
                    url if is_url(url) => url.to_owned(),
                    s => before_description(s).to_owned(),
                });
                add_related(
                    docs,
                    related.filter(|s| !s.is_empty()),
                    (number, number + 1),
                );
            }
        }
        Section::Other => docs.sections.push((title.trim().to_owned(), text)),
    }
}

/// Adds what is `related` to `docs`, written in `lines`.
fn add_related(docs: &mut Docs, related: impl IntoIterator<Item = String>, lines: (usize, usize)) {
    docs.see_also.extend(related);
    docs.see_also_lines.resize(docs.see_also.len(), lines);
}

/// The name `text` starts with, before the `:` of its description: one at
/// the end or before a space, as others are part of the name (`a::b`).
fn before_description(text: &str) -> &str {
    let ends = |&(i, _): &(usize, &str)| {
        let after = &text[i + 1..];
        after.is_empty() || after.starts_with(char::is_whitespace)
    };
    let end = text.match_indices(':').find(ends);
    end.map_or(text, |(i, _)| &text[..i]).trim_end()
}

/// A return value from a section's entries (for typed ones) or its text.
fn merge_return(entries: Vec<Entry>, text: String) -> Option<Entry> {
    match entries.into_iter().next() {
        Some(entry) => Some(Entry {
            name: None,
            ..entry
        }),
        None => Some(Entry {
            text,
            ..Entry::default()
        }),
    }
}

// -- Google ------------------------------------------------------------------

fn google(text: &str) -> Docs {
    let mut docs = Docs::default();
    let lines: Vec<&str> = text.lines().collect();
    let mut body = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let header = (!line.starts_with(char::is_whitespace))
            .then(|| line.trim().strip_suffix(':'))
            .flatten()
            .and_then(|t| google_section(t).map(|k| (t, k)));
        let Some((title, kind)) = header else {
            body.push(line);
            i += 1;
            continue;
        };
        i += 1;
        let start = i;
        while i < lines.len()
            && (lines[i].trim().is_empty() || lines[i].starts_with(char::is_whitespace))
        {
            i += 1;
        }
        let content = &lines[start..i];
        let entries = match kind {
            Section::Params | Section::TypeParams | Section::Attributes => {
                google_entries(content, true)
            }
            Section::Raises => google_entries(content, false)
                .into_iter()
                .map(|e| Entry {
                    ty: e.name,
                    name: None,
                    text: e.text,
                    ..Entry::default()
                })
                .collect(),
            Section::Returns | Section::Yields => google_return(content),
            _ => Vec::new(),
        };
        add_section(&mut docs, kind, title, entries, (content, start));
    }
    docs.body = block(&body);
    docs
}

/// Entries of a Google section: `name (type): text` lines, with more
/// indented continuation lines.
fn google_entries(lines: &[&str], typed: bool) -> Vec<Entry> {
    let base = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| indent_of(l))
        .min()
        .unwrap_or(0);
    let mut out: Vec<(Entry, Vec<&str>)> = Vec::new();
    for line in lines {
        if !line.trim().is_empty() && indent_of(line) == base {
            let (head, rest) = line.trim().split_once(':').unwrap_or((line.trim(), ""));
            let (name, ty) = match head.split_once('(') {
                Some((name, ty)) if typed => (
                    name.trim().to_owned(),
                    Some(ty.trim_end_matches(')').trim().to_owned()),
                ),
                _ => (head.trim().to_owned(), None),
            };
            out.push((
                Entry {
                    name: Some(name),
                    ty,
                    ..Entry::default()
                },
                vec![rest.trim()],
            ));
        } else if let Some((_, text)) = out.last_mut() {
            text.push(line);
        }
    }
    out.into_iter()
        .map(|(mut entry, text)| {
            entry.text = join_continued(&text);
            entry
        })
        .collect()
}

/// A Google `Returns:` section: `type: text`, or only text.
fn google_return(lines: &[&str]) -> Vec<Entry> {
    let text = block(lines);
    let first = text.lines().next().unwrap_or_default();
    match first.split_once(':') {
        Some((ty, rest)) if !ty.contains(' ') || ty.contains(['[', '<', '|']) => {
            let mut description = vec![rest.trim()];
            description.extend(text.lines().skip(1));
            vec![Entry {
                name: None,
                ty: Some(ty.trim().to_owned()),
                text: join_continued(&description),
                ..Entry::default()
            }]
        }
        _ => vec![Entry {
            text,
            ..Entry::default()
        }],
    }
}

/// A first line and continuation lines (any indentation) as one text,
/// keeping line and paragraph breaks (so each line can be found in the
/// source: [`locate`]).
fn join_continued(lines: &[&str]) -> String {
    let first = lines.first().map_or("", |l| l.trim());
    let more = lines.get(1..).unwrap_or_default();
    let rest = block(more);
    match (first.is_empty(), rest.is_empty()) {
        (_, true) => first.to_owned(),
        (true, false) => rest,
        (false, false) => {
            let blank = more.iter().take_while(|l| l.trim().is_empty()).count();
            format!("{first}\n{}{rest}", "\n".repeat(blank))
        }
    }
}

// -- NumPy -------------------------------------------------------------------

fn numpy(text: &str) -> Docs {
    let mut docs = Docs::default();
    let lines: Vec<&str> = text.lines().collect();
    let mut body = Vec::new();
    let mut i = 0;
    let is_header = |i: usize| {
        numpy_section(lines[i].trim()).is_some()
            && lines.get(i + 1).is_some_and(|n| is_underline(n.trim()))
    };
    while i < lines.len() {
        if !is_header(i) {
            body.push(lines[i]);
            i += 1;
            continue;
        }
        let title = lines[i].trim();
        let kind = numpy_section(title).unwrap_or(Section::Other);
        i += 2;
        let start = i;
        while i < lines.len() && !is_header(i) {
            i += 1;
        }
        let content = &lines[start..i];
        let entries = match kind {
            Section::Params | Section::TypeParams | Section::Attributes => numpy_entries(content),
            Section::Returns | Section::Yields | Section::Raises => numpy_entries(content)
                .into_iter()
                .map(|e| match e.ty {
                    // `name : type`, or only a type.
                    Some(ty) => Entry {
                        name: e.name,
                        ty: Some(ty),
                        text: e.text,
                        ..Entry::default()
                    },
                    None => Entry {
                        name: None,
                        ty: e.name,
                        text: e.text,
                        ..Entry::default()
                    },
                })
                .collect(),
            _ => Vec::new(),
        };
        let entries = if kind == Section::Raises {
            entries
                .into_iter()
                .map(|e| Entry { name: None, ..e })
                .collect()
        } else {
            entries
        };
        add_section(&mut docs, kind, title, entries, (content, start));
    }
    docs.body = block(&body);
    docs
}

/// Entries of a NumPy section: `name : type` lines (or only a name or a
/// type), each with an indented description below.
fn numpy_entries(lines: &[&str]) -> Vec<Entry> {
    let base = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| indent_of(l))
        .min()
        .unwrap_or(0);
    let mut out: Vec<(Entry, Vec<&str>)> = Vec::new();
    for line in lines {
        if !line.trim().is_empty() && indent_of(line) == base {
            let head = line.trim();
            let (name, ty) = match head.split_once(" : ").or_else(|| head.split_once(':')) {
                Some((name, ty)) => (name.trim().to_owned(), Some(ty.trim().to_owned())),
                None => (head.to_owned(), None),
            };
            out.push((
                Entry {
                    name: Some(name),
                    ty: ty.filter(|t| !t.is_empty()),
                    ..Entry::default()
                },
                Vec::new(),
            ));
        } else if let Some((_, text)) = out.last_mut() {
            text.push(line);
        }
    }
    out.into_iter()
        .map(|(mut entry, text)| {
            entry.text = block(&text);
            entry
        })
        .collect()
}

// -- Sphinx field lists ----------------------------------------------------

/// The name and first line of a field (`:name: text`), its marker read as
/// docutils does: it ends at a colon with a space or nothing after it, so
/// a line starting with a role (`` :func:`x` ``) is no field, and an
/// escaped one (`\:`) is part of the name.
fn field(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix(':')?;
    for (at, _) in rest.match_indices(':') {
        let (name, after) = (&rest[..at], &rest[at + 1..]);
        if name.ends_with('\\') {
            continue;
        }
        if after.starts_with('`') {
            return None;
        }
        if after.is_empty() || after.starts_with(char::is_whitespace) {
            let named = !name.is_empty() && name.trim() == name;
            return named.then_some((name, after));
        }
    }
    None
}

fn sphinx(text: &str) -> Docs {
    let mut docs = Docs::default();
    let mut body = Vec::new();
    // (field name words, text lines, the number of the first)
    let mut fields: Vec<(Vec<String>, Vec<&str>, usize)> = Vec::new();
    // Whether the last field goes on: to the next unindented line.
    let mut open = false;
    for (number, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        if indent_of(line) == 0
            && let Some((name, value)) = field(trimmed)
        {
            let words = name
                .split_whitespace()
                .map(|w| w.replace("\\:", ":"))
                .collect();
            fields.push((words, vec![value.trim()], number));
            open = true;
            continue;
        }
        match fields.last_mut() {
            Some((_, lines, _)) if open && (line.trim().is_empty() || indent_of(line) > 0) => {
                lines.push(line);
            }
            _ => {
                if open {
                    // The blank line before it went to the field.
                    body.push("");
                    open = false;
                }
                body.push(line);
            }
        }
    }
    let mut types: Vec<(String, String)> = Vec::new();
    let mut rtype = None;
    for (words, lines, first) in fields {
        let text = join_continued(&lines);
        let kind = words.first().map_or("", String::as_str);
        match (kind, &words[1..]) {
            ("param" | "parameter" | "arg" | "argument" | "key" | "keyword", rest) => {
                let (ty, name) = match rest {
                    [name] => (None, name.clone()),
                    [ty @ .., name] if !ty.is_empty() => (Some(ty.join(" ")), name.clone()),
                    _ => continue,
                };
                docs.params.push(Entry {
                    name: Some(name),
                    ty,
                    text,
                    ..Entry::default()
                });
            }
            ("type", [name]) => types.push((name.clone(), text)),
            ("returns" | "return", _) => {
                docs.returns = Some(Entry {
                    text,
                    ..Entry::default()
                })
            }
            ("rtype", _) => rtype = Some(text),
            ("raises" | "raise" | "except" | "exception", rest) => docs.raises.push(Entry {
                name: None,
                ty: (!rest.is_empty()).then(|| rest.join(" ")),
                text,
                ..Entry::default()
            }),
            ("yields" | "yield", _) => {
                docs.yields = Some(Entry {
                    text,
                    ..Entry::default()
                })
            }
            ("deprecated", _) => docs.deprecated = Some(text),
            ("versionadded" | "since", _) => docs.since = Some(text),
            ("seealso" | "see", _) => {
                add_related(
                    &mut docs,
                    tags::related(&text),
                    (first, first + lines.len()),
                );
            }
            (other, _) => docs.sections.push((other.to_owned(), text)),
        }
    }
    for (name, ty) in types {
        if let Some(p) = docs
            .params
            .iter_mut()
            .find(|p| p.name.as_deref() == Some(&name))
        {
            p.ty.get_or_insert(ty);
        }
    }
    if let Some(ty) = rtype {
        docs.returns.get_or_insert_with(Entry::default).ty = Some(ty);
    }
    docs.body = block(&body);
    docs
}

// -- Fences ------------------------------------------------------------------

/// The fence a line opens or closes a fenced code block with: its
/// character and length.
pub fn fence(line: &str) -> Option<(char, usize)> {
    if indent_of(line) > 3 {
        return None;
    }
    let trimmed = line.trim_start();
    let c = trimmed.chars().next().filter(|&c| c == '`' || c == '~')?;
    let len = trimmed.chars().take_while(|&x| x == c).count();
    // Backticks closed on the line are inline code.
    let inline = c == '`' && trimmed[len..].contains('`');
    (len >= 3 && !inline).then_some((c, len))
}

/// Where the content of a list item starting on `line` begins: the bytes of
/// its markers (`- `, `* `, `+ `, `1. `, `1) `; several for nested items),
/// with the spaces around them. 0 if no item starts there.
pub fn list_content(line: &str) -> usize {
    let mut at = 0;
    loop {
        let rest = line[at..].trim_start();
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let marker = match rest.as_bytes().get(digits) {
            Some(b'-' | b'*' | b'+') if digits == 0 => 1,
            Some(b'.' | b')') if (1..=9).contains(&digits) => digits + 1,
            _ => return at,
        };
        let after = &rest[marker..];
        let spaces = after.len() - after.trim_start().len();
        // After five spaces the item starts with indented code.
        if !(1..=4).contains(&spaces) {
            return at;
        }
        at = line.len() - after.len() + spaces;
    }
}

/// Whether `line` is past a list item whose content begins at `content`
/// ([`list_content`]; 0 is no item), which ends the blocks in it.
pub fn leaves_item(content: usize, line: &str) -> bool {
    !line.trim().is_empty() && indent_of(line) < content
}

/// Whether `line`, a fence line, closes a block `open` opened.
pub fn closes(open: (char, usize), line: &str) -> bool {
    fence(line).is_some_and(|(c, len)| {
        c == open.0 && len >= open.1 && line.trim()[len..].trim().is_empty()
    })
}

/// The commands that hold code in Doxygen comments, and their ends.
const CODE_COMMANDS: [(&str, &str); 2] = [("code", "endcode"), ("verbatim", "endverbatim")];

/// What closes a code block.
#[derive(Debug, Clone, Copy)]
enum CodeEnd {
    /// A fence such as this.
    Fence((char, usize)),
    /// This Doxygen command, anywhere in a line.
    Command(&'static str),
}

/// Finds the lines of a doc comment that are code, read in order.
struct CodeBlocks {
    fences: bool,
    commands: bool,
    /// The end of the code block around the next line, and where the
    /// content of the list item it started begins.
    open: Option<(CodeEnd, usize)>,
}

impl CodeBlocks {
    /// `fences` is whether the comment's markup has fenced code blocks.
    fn new(style: DocStyle, fences: bool) -> Self {
        Self {
            fences,
            commands: style == DocStyle::Doxygen,
            open: None,
        }
    }

    /// Whether `line`, the next one, is in a code block, or opens or
    /// closes one.
    fn holds(&mut self, line: &str) -> bool {
        if self
            .open
            .is_some_and(|(_, content)| leaves_item(content, line))
        {
            self.open = None;
        }
        if let Some((end, _)) = self.open {
            let closed = match end {
                CodeEnd::Fence(open) => closes(open, line.trim_start()),
                CodeEnd::Command(name) => has_command(line, name),
            };
            if closed {
                self.open = None;
            }
            return true;
        }
        // A list item's own line may open one after its marker.
        let mut start = list_content(line);
        // Doxygen's `-#` items too.
        if self.commands
            && let Some(text) = line[start..].trim_start().strip_prefix("-#")
            && text.starts_with(char::is_whitespace)
        {
            start = line.len() - text.len();
        }
        let content = line[start..].trim_start();
        if self.fences
            && let Some(fence) = fence(content)
        {
            self.open = Some((CodeEnd::Fence(fence), start));
            return true;
        }
        let opened = CODE_COMMANDS
            .iter()
            .find(|(name, _)| self.commands && command(content) == Some(name));
        let Some(&(_, end)) = opened else {
            return false;
        };
        if !has_command(content, end) {
            self.open = Some((CodeEnd::Command(end), start));
        }
        true
    }
}

/// The name of the Doxygen command `text` starts with (`\name`, `@name`).
fn command(text: &str) -> Option<&str> {
    let rest = text.strip_prefix(['\\', '@'])?;
    let end = rest
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    Some(&rest[..end])
}

/// Whether the Doxygen command `name` is in `line`.
fn has_command(line: &str, name: &str) -> bool {
    line.match_indices(['\\', '@'])
        .any(|(at, _)| command(&line[at..]) == Some(name))
}

/// Where `piece`, a part of doc comment `docs` (its summary, a
/// parameter's text...), comes from in the source file, given `map`, where
/// `docs` comes from (as [`Item::docs_map`] records it): pairs of a run of
/// `piece` (offsets in the piece) and its bytes in the source. The piece's
/// first line must end a line of `docs`, and its other lines must be the
/// lines after it, in order, each with its leading and trailing whitespace
/// ignored; blank lines map nothing, nor do those `map` does not cover
/// (text copied from another comment). Empty when that fails (the piece was
/// rewrapped) or when more than one place fits (the same text twice): its
/// place is then unknown.
///
/// For more than one piece of the same comment, use [`Locator`].
///
/// [`Item::docs_map`]: crate::model::Item::docs_map
pub fn locate(docs: &str, map: &[DocSpan], piece: &str) -> Vec<DocSpan> {
    Locator::new(docs, map).locate(piece)
}

/// [`locate`] for the pieces of one doc comment.
#[derive(Debug)]
pub struct Locator<'a> {
    map: &'a [DocSpan],
    lines: Vec<&'a str>,
    /// Where each line starts.
    starts: Vec<usize>,
    /// The lines in the order of their text read backwards, so that those
    /// with one end are together.
    by_end: Vec<usize>,
    /// Whether the pairs of `map` are in the order of the text.
    ordered: bool,
}

impl<'a> Locator<'a> {
    /// For the pieces of `docs`, which comes from where `map` says.
    pub fn new(docs: &'a str, map: &'a [DocSpan]) -> Self {
        let lines: Vec<&str> = docs.split('\n').collect();
        let starts = lines
            .iter()
            .scan(0, |at, line| {
                let start = *at;
                *at += line.len() + 1;
                Some(start)
            })
            .collect();
        let mut by_end: Vec<usize> = (0..lines.len()).collect();
        by_end.sort_by(|&a, &b| backwards(lines[a]).cmp(backwards(lines[b])));
        let ordered = map.iter().all(|p| p.text[0] <= p.text[1])
            && map.windows(2).all(|p| p[0].text[1] <= p[1].text[0]);
        Self {
            map,
            lines,
            starts,
            by_end,
            ordered,
        }
    }

    /// The lines that end with `end`, but for whitespace after it.
    fn ending(&self, end: &str) -> impl Iterator<Item = usize> {
        let from = self
            .by_end
            .partition_point(|&k| backwards(self.lines[k]).lt(backwards(end)));
        self.by_end[from..]
            .iter()
            .copied()
            .take_while(move |&k| self.lines[k].trim_end().ends_with(end))
    }

    /// The pairs of the map that may cover the text from `from` to `to`.
    fn pairs(&self, from: usize, to: usize) -> &'a [DocSpan] {
        if !self.ordered {
            return self.map;
        }
        let first = self.map.partition_point(|p| p.text[1] as usize <= from);
        let rest = &self.map[first..];
        &rest[..rest.partition_point(|p| (p.text[0] as usize) < to)]
    }

    /// Where `piece` comes from, as [`locate`] says.
    pub fn locate(&self, piece: &str) -> Vec<DocSpan> {
        let wanted: Vec<&str> = piece.lines().collect();
        let Some(first) = wanted.first().map(|w| w.trim_end()) else {
            return Vec::new();
        };
        if self.map.is_empty() || first.trim().is_empty() {
            return Vec::new();
        }
        let fits = |k: usize| {
            wanted[1..].iter().enumerate().all(|(i, w)| {
                self.lines
                    .get(k + 1 + i)
                    .is_some_and(|l| l.trim() == w.trim())
            })
        };
        let mut places = self.ending(first).filter(|&k| fits(k));
        let (Some(k), None) = (places.next(), places.next()) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut piece_at = 0usize;
        for (i, want) in wanted.iter().enumerate() {
            let line = self.lines[k + i];
            let content = if i == 0 { first } else { want.trim() };
            // Where the content sits in `docs`, and in the piece.
            let in_line = if i == 0 {
                line.trim_end().len() - first.len()
            } else {
                line.len() - line.trim_start().len()
            };
            let in_piece = piece_at + (want.len() - want.trim_start().len()) * usize::from(i > 0);
            piece_at += want.len() + 1;
            if content.is_empty() {
                continue;
            }
            let from = self.starts[k + i] + in_line;
            // Trailing whitespace both have is mapped too: a finding on it
            // (trailing-whitespace) needs a place.
            let trailing = |l: &str| l.len() - l.trim_end().len();
            let len = content.len() + trailing(want).min(trailing(line));
            let mapped = map_run(self.pairs(from, from + len), from, from + len, in_piece);
            out.extend(mapped.into_iter().flatten());
        }
        out
    }

    /// The bytes in the source of each of [`Docs::see_also`] of the comment,
    /// `docs`: `None` for one that is no name or URL, or whose place is
    /// unknown.
    pub fn locate_related(&self, docs: &Docs) -> Vec<Option<[u32; 2]>> {
        // Where the one before ends: its line and column.
        let mut last = (0, 0);
        let lines = docs.see_also_lines.iter().map(|&(from, to)| from..to);
        let lines = lines.chain(std::iter::repeat(0..0));
        docs.see_also
            .iter()
            .zip(lines)
            .map(|(name, mut numbers)| {
                if !(is_name(name) || is_url(name)) {
                    return None;
                }
                let (number, column) = numbers.find_map(|number| {
                    let line = self.lines.get(number)?;
                    let mut found = line.match_indices(name.as_str()).map(|(at, _)| at);
                    let column = found.find(|&at| {
                        (number, at) >= last
                            && starts_related(&line[..at])
                            && ends_related(&line[at + name.len()..])
                    })?;
                    Some((number, column))
                })?;
                last = (number, column + name.len());
                let from = self.starts[number] + column;
                let to = from + name.len();
                let mapped = map_run(self.pairs(from, to), from, to, 0)?;
                Some([mapped.first()?.source[0], mapped.last()?.source[1]])
            })
            .collect()
    }
}

/// Whether one of a list of related items may start after `before`, on its
/// line: there is a comma, a tag or the marker of a list item, or nothing.
fn starts_related(before: &str) -> bool {
    let trimmed = before.trim_end();
    if trimmed.is_empty() || trimmed.ends_with(',') {
        return true;
    }
    let word = trimmed.rsplit(char::is_whitespace).next();
    trimmed.len() < before.len()
        && word.is_some_and(|w| w == "-" || w.starts_with(['@', '\\']) || w.ends_with(':'))
}

/// Whether one of a list of related items may end before `after`, on its
/// line: there is a comma or nothing, or first a full stop or the colon of a
/// description.
fn ends_related(after: &str) -> bool {
    let after = after.trim_start();
    if let Some(rest) = after.strip_prefix(['.', ':']) {
        return rest.is_empty() || rest.starts_with(|c: char| c == ',' || c.is_whitespace());
    }
    after.is_empty() || after.starts_with(',')
}

/// The bytes of `line` from its end, without the whitespace there.
fn backwards(line: &str) -> impl Iterator<Item = u8> {
    line.trim_end().bytes().rev()
}

/// Whether `text` is the name of an item, as code has it: one word, with
/// or without the parameters of a function, or a C++ operator.
pub fn is_name(text: &str) -> bool {
    let name = without_parameters(text);
    let name = match operator(name) {
        Some(end) if end == name.len() => name.trim_end_matches(OPERATOR),
        _ => name,
    };
    name.starts_with(|c: char| c.is_alphanumeric() || "_$~@#:.".contains(c))
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || "_$~@#:./<>-".contains(c))
        && name.contains(|c: char| c.is_alphanumeric())
        && !is_url(text)
}

/// `name` without the parameters after it (`f(int, char)`).
pub fn without_parameters(name: &str) -> &str {
    // `operator()` has parentheses of its own.
    let from = operator(name).unwrap_or(0);
    match name[from..].find('(') {
        Some(at) if name.ends_with(')') => &name[..from + at],
        _ => name,
    }
}

/// The characters of C++'s operators.
const OPERATOR: &[char] = &[
    '=', '+', '-', '*', '/', '%', '&', '|', '^', '!', '<', '>', '[', ']', '~', '(', ')',
];

/// Where the C++ operator `name` names (`V::operator==`) ends in it.
fn operator(name: &str) -> Option<usize> {
    let at = name.find("operator")?;
    if !(at == 0 || name[..at].ends_with([':', '.'])) {
        return None;
    }
    let from = at + "operator".len();
    let rest = &name[from..];
    let len = if rest.starts_with("()") {
        2
    } else {
        rest.find(|c| c == '(' || !OPERATOR.contains(&c))
            .unwrap_or(rest.len())
    };
    (len > 0).then_some(from + len)
}

/// Whether `text` is a web address and nothing else.
pub fn is_url(text: &str) -> bool {
    ["http://", "https://"].iter().any(|scheme| {
        text.strip_prefix(scheme)
            .is_some_and(|rest| !rest.is_empty())
    }) && !text.contains(char::is_whitespace)
}

/// The pairs of `map` covering `docs` bytes `[from, to)`, moved to start
/// at `at` in the piece: equal-length pairs cut to the run, others (a
/// placeholder) only when wholly inside it. `None` when no pair covers
/// part of the run.
fn map_run(map: &[DocSpan], from: usize, to: usize, at: usize) -> Option<Vec<DocSpan>> {
    let (from, to, at) = (
        u32::try_from(from).ok()?,
        u32::try_from(to).ok()?,
        u32::try_from(at).ok()?,
    );
    let mut out = Vec::new();
    let mut covered = 0;
    for pair in map {
        let [ts, te] = pair.text;
        let [ss, se] = pair.source;
        let (lo, hi) = (ts.max(from), te.min(to));
        if lo >= hi {
            continue;
        }
        if te - ts == se - ss {
            out.push(DocSpan {
                text: [lo - from + at, hi - from + at],
                source: [ss + (lo - ts), ss + (hi - ts)],
            });
        } else if ts >= from && te <= to {
            out.push(*pair);
            if let Some(last) = out.last_mut() {
                last.text = [ts - from + at, te - from + at];
            }
        } else {
            continue;
        }
        covered += hi - lo;
    }
    (covered == to - from).then_some(out)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn entry(name: Option<&str>, ty: Option<&str>, text: &str) -> Entry {
        Entry {
            name: name.map(str::to_owned),
            ty: ty.map(str::to_owned),
            text: text.to_owned(),
            ..Entry::default()
        }
    }

    #[test]
    fn group_tags_by_style() {
        let names = |t: &str, s| take_groups(t, s, true).1;
        for style in [
            DocStyle::Plain,
            DocStyle::Sphinx,
            DocStyle::Google,
            DocStyle::Numpy,
        ] {
            assert_eq!(
                names("Text.\n\n:group: Unit helpers \n:group: io", style),
                ["Unit helpers", "io"]
            );
            assert!(names("Text.\n\n    :group: x\n\nSee :group: y\n:group:z", style).is_empty());
            assert!(names("@group x", style).is_empty());
            // Unindented is relative to what the lines after the first share.
            assert_eq!(names("Text.\n\n    :group: x\n    More.", style), ["x"]);
        }
        let tags = DocStyle::Jsdoc;
        assert_eq!(
            names("@group Unit helpers\n  \\ingroup a b\n@ingroup a", tags),
            ["Unit helpers", "a", "b"]
        );
        assert!(names(":group: x\n@grouped y\nin @group z", tags).is_empty());
    }

    #[test]
    fn tags_in_code_are_text() {
        let text =
            "Text.\n\n```\n:group: x\n@group y\n```\n\n- Item:\n\n  ~~~\n  @group z\n  ~~~\n";
        for style in [DocStyle::Plain, DocStyle::Doxygen, DocStyle::Jsdoc] {
            assert_eq!(
                take_groups(text, style, true),
                (text.to_owned(), Vec::new())
            );
        }
    }

    #[test]
    fn code_on_a_list_items_own_line() {
        for text in [
            "- ```text\n  :group: x\n  @group x\n  ```\n\n:group: units\n@group units",
            "1. ~~~\n   @group x\n   ~~~\n\n:group: units\n@group units",
            "- a\n\n  - 2) ```\n       @group x\n       ```\n\n:group: units\n@group units",
        ] {
            for style in [DocStyle::Plain, DocStyle::Doxygen, DocStyle::Jsdoc] {
                assert_eq!(take_groups(text, style, true).1, ["units"], "{text}");
            }
        }
    }

    #[test]
    fn unclosed_code_ends_with_its_list_item() {
        for text in [
            "- ```text\n  :group: x\n\n:group: units",
            // In a docstring, whose lines after the first are indented.
            "Text.\n\n    - ```text\n      :group: x\n\n    :group: units",
        ] {
            assert_eq!(
                take_groups(text, DocStyle::Plain, true).1,
                ["units"],
                "{text}"
            );
        }
        // Outside a list it runs to the end.
        let text = "```text\n:group: x\n\n:group: units";
        assert!(take_groups(text, DocStyle::Plain, true).1.is_empty());
    }

    #[test]
    fn list_markers() {
        for (line, content) in [
            ("- a", 2),
            ("  * a", 4),
            ("+   a", 4),
            ("12. a", 4),
            ("1) - a", 5),
            ("a", 0),
            ("  a", 0),
            ("-a", 0),
            ("-", 0),
            ("1.a", 0),
            (". a", 0),
            ("1234567890. a", 0),
            // Five spaces: the item starts with indented code.
            ("-     a", 0),
        ] {
            assert_eq!(list_content(line), content, "{line:?}");
        }
    }

    #[test]
    fn headings_without_fences_hide_no_tag() {
        let text = "Draw.\n\nDetails\n~~~~~~~\n\nText.\n\n:group: units";
        assert_eq!(take_groups(text, DocStyle::Sphinx, false).1, ["units"]);
        // Inline code in three backticks opens no block.
        let text = "```x``` is.\n\n:group: units";
        assert_eq!(take_groups(text, DocStyle::Plain, true).1, ["units"]);
    }

    #[test]
    fn tag_without_a_name_is_removed() {
        for (text, style) in [(":group:", DocStyle::Plain), ("@group", DocStyle::Jsdoc)] {
            let (rest, names) = take_groups(text, style, true);
            assert!(rest.trim().is_empty() && names.is_empty(), "{rest:?}");
        }
    }

    #[test]
    fn blanked_tags_keep_offsets() {
        let text = "One.\n\n:group: caf\u{e9}\n\nTwo.";
        let (rest, _) = take_groups(text, DocStyle::Plain, true);
        assert_eq!(rest.len(), text.len());
        let at = u32::try_from(text.find("Two").unwrap()).unwrap();
        let end = u32::try_from(text.len()).unwrap();
        let map = [DocSpan {
            text: [0, end],
            source: [100, 100 + end],
        }];
        let docs = parse(&rest, DocStyle::Plain);
        let spans = locate(&rest, &map, &docs.body);
        assert_eq!(spans.last().unwrap().source, [100 + at, 104 + at]);
    }

    #[test]
    fn fields_around_a_tag() {
        let (rest, names) = take_groups(
            ":param a: A.\n:group: x\n:param b: B.",
            DocStyle::Sphinx,
            true,
        );
        assert_eq!(names, ["x"]);
        let docs = parse(&rest, DocStyle::Sphinx);
        assert_eq!(
            docs.params,
            [entry(Some("a"), None, "A."), entry(Some("b"), None, "B.")]
        );
        assert!(docs.sections.is_empty() && docs.body.is_empty());
    }

    #[test]
    fn plain_keeps_headings() {
        let text = "Adds.\n\n# Arguments\n\n* `a` - The first.\n\n# Examples\n\nNone.";
        let docs = parse(text, DocStyle::Plain);
        assert_eq!(docs.body, text);
        assert!(serde_json::from_str::<DocStyle>("\"headings\"").is_err());
    }

    #[test]
    fn google_style() {
        let docs = parse(
            "Fetch rows.\n\n    More about it.\n\n    Args:\n        table (str): The table,\n            by name.\n        keys: Keys.\n\n    Returns:\n        dict: Rows by key.\n\n    Raises:\n        IOError: When it fails.\n\n    Example:\n        >>> fetch('t')\n\n    Note:\n        Slow.\n",
            DocStyle::Google,
        );
        assert_eq!(docs.body, "Fetch rows.\n\nMore about it.");
        assert_eq!(
            docs.params,
            [
                entry(Some("table"), Some("str"), "The table,\nby name."),
                entry(Some("keys"), None, "Keys.")
            ]
        );
        assert_eq!(
            docs.returns,
            Some(entry(None, Some("dict"), "Rows by key."))
        );
        assert_eq!(
            docs.raises,
            [entry(None, Some("IOError"), "When it fails.")]
        );
        assert_eq!(docs.examples[0].text, ">>> fetch('t')");
        assert!(docs.examples.len() == 1 && !docs.examples[0].code);
        assert_eq!(docs.sections, [("Note".to_owned(), "Slow.".to_owned())]);
    }

    #[test]
    fn numpy_style() {
        let docs = parse(
            "Sum things.\n\nParameters\n----------\nx : int\n    The first.\ny\n    The second.\n\nReturns\n-------\nint\n    The sum.\n\nSee Also\n--------\nproduct : Multiply.\n",
            DocStyle::Numpy,
        );
        assert_eq!(docs.body, "Sum things.");
        assert_eq!(
            docs.params,
            [
                entry(Some("x"), Some("int"), "The first."),
                entry(Some("y"), None, "The second.")
            ]
        );
        assert_eq!(docs.returns, Some(entry(None, Some("int"), "The sum.")));
        assert_eq!(docs.see_also, ["product"]);
    }

    #[test]
    fn sphinx_text_after_the_fields_is_body() {
        let docs = parse(
            "Run it.\n\n:param x: The x,\n    really.\n\n    More of it.\n\nFirst.\n\nSecond.\n\n.. tab-set::\n\n   .. tab-item:: Linux\n\n      Use apt.\n\n:returns: A y.\n",
            DocStyle::Sphinx,
        );
        assert_eq!(
            docs.params,
            [entry(Some("x"), None, "The x,\nreally.\n\nMore of it.")]
        );
        assert_eq!(docs.returns, Some(entry(None, None, "A y.")));
        assert!(
            docs.body.ends_with(
                "First.\n\nSecond.\n\n.. tab-set::\n\n   .. tab-item:: Linux\n\n      Use apt."
            ),
            "{}",
            docs.body
        );
    }

    #[test]
    fn sphinx_escaped_colon_does_not_end_a_field_name() {
        let docs = parse(":param a\\: b: text", DocStyle::Sphinx);
        assert_eq!(docs.params, [entry(Some("b"), Some("a:"), "text")]);
    }

    #[test]
    fn sphinx_line_starting_with_a_role_is_no_field() {
        for line in [
            ":index:`Widget`",
            ":py:func:`run` does it.",
            ":func:`a`: the first.",
        ] {
            let docs = parse(line, DocStyle::Sphinx);
            assert_eq!(docs.body, line);
            assert!(docs.sections.is_empty(), "{docs:?}");
        }
        // The marker's end is the colon before a space, or the line's end.
        let docs = parse(":returns:\n    A :class:`Thing`.", DocStyle::Sphinx);
        assert!(docs.returns.is_some(), "{docs:?}");
    }

    #[test]
    fn sphinx_style() {
        let docs = parse(
            "Open it.\n\n:param str path: Where.\n:param mode: How,\n   in detail.\n:type mode: int\n:returns: A handle.\n:rtype: File\n:raises OSError: If missing.\n",
            DocStyle::Sphinx,
        );
        assert_eq!(docs.body, "Open it.");
        assert_eq!(
            docs.params,
            [
                entry(Some("path"), Some("str"), "Where."),
                entry(Some("mode"), Some("int"), "How,\nin detail.")
            ]
        );
        assert_eq!(docs.returns, Some(entry(None, Some("File"), "A handle.")));
        assert_eq!(docs.raises, [entry(None, Some("OSError"), "If missing.")]);
    }

    #[test]
    fn paragraph_after_a_first_line_stays_one() {
        let sphinx = parse("T.\n\n:param x: A.\n\n    B.\n", DocStyle::Sphinx);
        assert_eq!(sphinx.params[0].text, "A.\n\nB.");
        let google = parse("T.\n\nArgs:\n    x: A.\n\n        B.\n", DocStyle::Google);
        assert_eq!(google.params[0].text, "A.\n\nB.");
    }

    #[test]
    fn auto_is_not_a_style() {
        assert!(serde_json::from_str::<DocStyle>("\"auto\"").is_err());
        assert_eq!(DocStyle::default(), DocStyle::Plain);
    }

    #[test]
    fn plain_text_is_all_body() {
        let docs = parse("Just text.\n\nArgs are fine here.", DocStyle::Plain);
        assert_eq!(docs.body, "Just text.\n\nArgs are fine here.");
        assert_eq!(
            parse("Text.\n\nArgs:\n    x: y", DocStyle::Plain).body,
            "Text.\n\nArgs:\n    x: y"
        );
    }
}

#[cfg(test)]
mod locate_tests {
    use super::*;
    use crate::model::{DocSpan, docs_map_of_lines};

    const DOCS: &str = "Sum two numbers.\n\nArgs:\n    x (int): the first\n        and more.\n";
    const LINES: [u32; 5] = [4, 25, 30, 40, 70];

    /// Where each located line starts in the source.
    fn starts(spans: &[DocSpan]) -> Vec<u32> {
        spans.iter().map(|s| s.source[0]).collect()
    }

    fn map() -> Vec<DocSpan> {
        docs_map_of_lines(DOCS, &LINES)
    }

    #[test]
    fn locate_body_and_param() {
        let docs = parse(DOCS, DocStyle::Google);
        let body = locate(DOCS, &map(), &docs.body);
        assert_eq!(starts(&body), [4]);
        assert_eq!(body[0].text, [0, 16]);
        assert_eq!(docs.params[0].text, "the first\nand more.");
        let param = locate(DOCS, &map(), &docs.params[0].text);
        assert_eq!(starts(&param), [40 + 13, 70 + 8]);
        assert_eq!(param[0].text, [0, 9]);
        assert_eq!(param[1].text, [10, 19]);
    }

    #[test]
    fn rewrapped_piece_is_not_located() {
        assert!(locate(DOCS, &map(), "the first and more.").is_empty());
    }

    #[test]
    fn uncovered_line_is_unknown() {
        let short = docs_map_of_lines(DOCS, &LINES[..4]);
        assert!(locate(DOCS, &short, "and more.").is_empty());
    }

    #[test]
    fn lines_of_unknown_place_are_left_out() {
        let docs = "one\ntwo\nthree\n";
        let map = docs_map_of_lines(docs, &[10, 20, 30]);
        let found = locate(docs, &[map[0], map[2]], docs);
        assert_eq!(found, [map[0], map[2]]);
        assert!(locate(docs, &[map[0], map[2]], "two").is_empty());
    }

    #[test]
    fn ambiguous_piece_is_not_located() {
        let docs = "Args:\n    a: The value, or None.\n    b: None.\n";
        let map = docs_map_of_lines(docs, &[0, 10, 40]);
        assert!(locate(docs, &map, "None.").is_empty());
    }

    #[test]
    fn trailing_whitespace_is_located() {
        // A lint finding on trailing spaces needs them mapped.
        let docs = "Run it.  \n\nMore.\n";
        let map = docs_map_of_lines(docs, &[100, 200, 300]);
        let spans = locate(docs, &map, "Run it.  \n\nMore.\n");
        assert_eq!(spans[0].text, [0, 9]);
        assert_eq!(spans[0].source, [100, 109]);
    }

    #[test]
    fn piece_ends_its_line() {
        assert_eq!(
            starts(&locate("x: x\n", &docs_map_of_lines("x: x\n", &[5]), "x")),
            [8]
        );
    }

    /// The text of each related item of `docs` where it is found, with its
    /// line and column.
    fn related_at(docs: &str, style: DocStyle) -> Vec<Option<(usize, usize, String)>> {
        // Each byte is twice as far in the source.
        let map: Vec<DocSpan> = (0..)
            .take(docs.len())
            .map(|i| DocSpan {
                text: [i, i + 1],
                source: [2 * i, 2 * i + 2],
            })
            .collect();
        let parsed = parse(docs, style);
        let places = Locator::new(docs, &map).locate_related(&parsed);
        assert_eq!(places.len(), parsed.see_also.len());
        let text = |[from, to]: [u32; 2]| {
            let (from, to) = (from as usize / 2, to as usize / 2);
            let line = docs[..from].matches('\n').count();
            let start = docs[..from].rfind('\n').map_or(0, |at| at + 1);
            (line, from - start, docs[from..to].to_owned())
        };
        places.into_iter().map(|p| p.map(text)).collect()
    }

    /// Those found, with their lines.
    fn related(docs: &str, style: DocStyle) -> Vec<(usize, String)> {
        let found = related_at(docs, style).into_iter().flatten();
        found.map(|(line, _, text)| (line, text)).collect()
    }

    /// Each at its own place, not where the same text is before.
    #[test]
    fn locate_related_after_the_others() {
        let at = |line, column, text: &str| Some((line, column, text.to_owned()));
        let of = related_at;
        for style in [DocStyle::Jsdoc, DocStyle::Doxygen] {
            assert_eq!(
                of("@see nope for details.\n@see nope", style),
                [None, at(1, 5, "nope")]
            );
            assert_eq!(of("@see - a - b\n@see b", style), [None, at(1, 5, "b")]);
            assert_eq!(of("@see\n  a\n  b\n@see b", style), [None, at(3, 5, "b")]);
            assert_eq!(
                of("@see f(A, B, C), B", style),
                [at(0, 5, "f(A, B, C)"), at(0, 17, "B")]
            );
            assert_eq!(
                of("@see a, a\n@see \u{e9}a, a", style),
                [
                    at(0, 5, "a"),
                    at(0, 8, "a"),
                    at(1, 5, "\u{e9}a"),
                    at(1, 10, "a")
                ]
            );
        }
        assert_eq!(
            of(
                "T.\n\nSee Also:\n\n    b: one, nope extra\n    nope: x\n",
                DocStyle::Google
            ),
            [at(4, 4, "b"), None, at(5, 4, "nope")]
        );
        assert_eq!(
            of("T.\n\n:seealso: a, b\n:see: a", DocStyle::Sphinx),
            [at(2, 10, "a"), at(2, 13, "b"), at(3, 6, "a")]
        );
    }

    /// Copied text has no place, and what is after it has.
    #[test]
    fn locate_related_after_a_copy() {
        let docs = "@see a\n@see a";
        let map = [DocSpan {
            text: [7, 13],
            source: [107, 113],
        }];
        let places = Locator::new(docs, &map).locate_related(&parse(docs, DocStyle::Jsdoc));
        assert_eq!(places, [None, Some([112, 113])]);
    }

    #[test]
    fn locate_related_in_every_style() {
        let found = |lines: &[(usize, &str)]| -> Vec<(usize, String)> {
            lines.iter().map(|&(l, n)| (l, n.to_owned())).collect()
        };
        let tags = "b, a and f\n@param a b\n@see b.a, a, f(int, char).\n@see - b\n";
        let expected = [(2, "b.a"), (2, "a"), (2, "f(int, char)"), (3, "b")];
        assert_eq!(related(tags, DocStyle::Jsdoc), found(&expected));
        assert_eq!(related(tags, DocStyle::Doxygen), found(&expected));
        assert_eq!(
            related("a\n\n:param a: b\n:see: b,\n    a\n", DocStyle::Sphinx),
            found(&[(3, "b"), (4, "a")])
        );
        assert_eq!(
            related(
                "a\n\nSee Also:\n    b: Not a.\n    a.b, a\n",
                DocStyle::Google
            ),
            found(&[(3, "b"), (4, "a.b"), (4, "a")])
        );
        assert_eq!(
            related(
                "a\n\nSee Also\n--------\nb : Not a.\na\n\nNotes\n-----\nb\n",
                DocStyle::Numpy
            ),
            found(&[(4, "b"), (5, "a")])
        );
    }

    #[test]
    fn locate_related_not_in_the_source() {
        let docs = "@see a\n";
        let parsed = parse(docs, DocStyle::Jsdoc);
        assert_eq!(Locator::new(docs, &[]).locate_related(&parsed), [None]);
    }

    #[test]
    fn continuation_lines_are_consecutive() {
        let docs = "a: one\nx\nthe\n";
        let map = docs_map_of_lines(docs, &[0, 10, 20]);
        assert!(locate(docs, &map, "one\nthe").is_empty());
    }

    #[test]
    fn blank_piece_lines_map_nothing() {
        let docs = "a\n\nb\n";
        let map = docs_map_of_lines(docs, &[0, 2, 3]);
        assert_eq!(starts(&locate(docs, &map, "a\n\nb")), [0, 3]);
    }

    #[test]
    fn locate_keeps_a_token_pair() {
        let token = crate::model::placeholder(0);
        assert_eq!(token.len(), 7);
        let docs = format!("x: See {token} now.");
        let map = vec![
            DocSpan {
                text: [0, 7],
                source: [200, 207],
            },
            DocSpan {
                text: [7, 14],
                source: [207, 218],
            },
            DocSpan {
                text: [14, 19],
                source: [218, 223],
            },
        ];
        let piece = format!("See {token} now.");
        assert_eq!(
            locate(&docs, &map, &piece),
            [
                DocSpan {
                    text: [0, 4],
                    source: [203, 207]
                },
                DocSpan {
                    text: [4, 11],
                    source: [207, 218]
                },
                DocSpan {
                    text: [11, 16],
                    source: [218, 223]
                },
            ]
        );
    }

    /// Every line that ends with the first of a piece is a place for it,
    /// not only equal ones, and two are none.
    #[test]
    fn pieces_are_found_by_the_ends_of_lines() {
        let docs = "a: The b\nThe b.\n  c: b.\n  more\n\nd: \u{e9}\nx\u{e9}\ny: b.\nlast  ";
        let starts: Vec<u32> = (0..9).map(|i| i * 100).collect();
        let map = crate::model::docs_map_of_lines(docs, &starts);
        let source = |piece: &str| -> Vec<[u32; 2]> {
            let found = locate(docs, &map, piece);
            found.iter().map(|s| s.source).collect()
        };
        assert_eq!(source("The b"), [[3, 8]]);
        assert_eq!(source("The b."), [[100, 106]]);
        assert_eq!(source("b.\nmore"), [[205, 207], [302, 306]]);
        assert_eq!(source("b."), Vec::<[u32; 2]>::new());
        assert_eq!(source("\u{e9}"), Vec::<[u32; 2]>::new());
        assert_eq!(source("d: \u{e9}"), [[500, 505]]);
        assert_eq!(source("last"), [[800, 804]]);
        assert_eq!(source("st  "), [[802, 806]]);
        assert_eq!(source("none"), Vec::<[u32; 2]>::new());
        // A map in any order.
        let mut turned = map.clone();
        turned.reverse();
        let found = locate(docs, &turned, "b.\nmore");
        assert_eq!(found, locate(docs, &map, "b.\nmore"));
        // A pair that ends before it starts covers nothing, and hides none.
        let pair = |text, source| DocSpan { text, source };
        let odd = [
            pair([0, 3], [0, 3]),
            pair([3, 3], [3, 3]),
            pair([4, 2], [4, 2]),
            pair([3, 6], [3, 6]),
        ];
        assert_eq!(locate("\rabb \r", &odd, "abb").len(), 2);
    }

    /// Neither the lines nor the map are read through for each piece, which
    /// takes far longer than this allows.
    #[test]
    fn many_pieces_are_located_fast() {
        let docs: String = (0..20_000).map(|i| format!("- p{i}: The {i}.\n")).collect();
        let starts: Vec<u32> = (0..=20_000).map(|i| i * 100).collect();
        let map = crate::model::docs_map_of_lines(&docs, &starts);
        let start = std::time::Instant::now();
        let locator = Locator::new(&docs, &map);
        for i in 0..20_000 {
            assert_eq!(locator.locate(&format!("The {i}.")).len(), 1);
        }
        assert_eq!(locator.locate(&docs).len(), 20_000);
        assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
    }
}
