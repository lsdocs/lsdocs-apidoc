//! The tags of a doc comment that stand for another item's documentation:
//! Doxygen's `\copydoc` and TSDoc's `{@inheritDoc}`.

use std::ops::Range;

use super::{CodeBlocks, DocStyle, command, parse_in, tags, take_groups};

/// What of an item's documentation a [`Copy`] stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// All of it. In the JSDoc style, that is its text and what it says of
    /// remarks, parameters and the return value, as TSDoc has it.
    All,
    /// Its first paragraph.
    Brief,
    /// What follows its first paragraph.
    Details,
}

/// A tag that stands for another item's documentation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyTag {
    /// Where it is in the doc comment.
    pub range: Range<usize>,
    /// What it copies.
    pub part: Part,
    /// The item's name as written; `None` for the one it overrides.
    pub target: Option<String>,
}

/// The tags in `text` that stand for another item's documentation, in
/// order. `fences` is whether its markup has fenced code blocks.
///
/// In the Doxygen style, `\copydoc name`, `\copybrief name` and
/// `\copydetails name` are anywhere in a line. In the JSDoc style, they are
/// `{@inheritDoc name}` and, for what the item overrides, `{@inheritDoc}`
/// or a line `@inheritDoc`. Tags in code are text.
pub fn copy_tags(text: &str, style: DocStyle, fences: bool) -> Vec<CopyTag> {
    let mut out = Vec::new();
    if !super::has_tags(style) {
        return out;
    }
    let mut code = CodeBlocks::new(style, fences);
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let start = at;
        at += line.len();
        let line = line.trim_end();
        if code.holds(line) {
            continue;
        }
        if let Some(rest) = tags::text_after_tag(line, style) {
            code.holds(rest);
        }
        if style == DocStyle::Doxygen {
            out.extend(commands(line, start));
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        let tag = &line[indent..];
        if tag.eq_ignore_ascii_case("@inheritdoc") {
            out.push(CopyTag {
                range: start + indent..start + line.len(),
                part: Part::All,
                target: None,
            });
        } else {
            out.extend(inline_tags(line, start));
        }
    }
    out
}

/// The `\copydoc` commands and the like in `line`, which starts at `start`.
fn commands(line: &str, start: usize) -> Vec<CopyTag> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(found) = line[at..].find(['\\', '@']) {
        let from = at + found;
        at = from + 1;
        let part = match command(&line[from..]) {
            Some("copydoc") => Part::All,
            Some("copybrief") => Part::Brief,
            Some("copydetails") => Part::Details,
            _ => continue,
        };
        let before = &line[..from];
        if in_code(before) || !(before.is_empty() || before.ends_with(char::is_whitespace)) {
            continue;
        }
        if let (Some(target), len) = target(&line[from..]) {
            at = from + len;
            out.push(CopyTag {
                range: start + from..start + at,
                part,
                target: Some(target.to_owned()),
            });
        }
    }
    out
}

/// Whether what follows `before` on its line is in inline code.
fn in_code(before: &str) -> bool {
    before.matches('`').count() % 2 == 1
}

/// The name after the command `tag` starts with, and where it ends:
/// parameters may hold spaces, `operator bool` does, and `const` may
/// follow.
fn target(tag: &str) -> (Option<&str>, usize) {
    let name = tag.find(char::is_whitespace).unwrap_or(tag.len());
    let from = tag.len() - tag[name..].trim_start().len();
    let mut end = name_end(tag, from);
    if tag[from..end].ends_with("operator") {
        let next = tag.len() - tag[end..].trim_start().len();
        end = name_end(tag, next);
    }
    if end == from {
        return (None, end);
    }
    let target = &tag[from..end];
    if target.ends_with(')')
        && let Some(rest) = tag[end..].trim_start().strip_prefix("const")
        && !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_')
    {
        end = tag.len() - rest.len();
    }
    (Some(target), end)
}

/// Where the word at `from` in `text` ends, spaces in parentheses and
/// angle brackets aside.
fn name_end(text: &str, from: usize) -> usize {
    // Not the brackets of `operator<`.
    let angles = !text[from..].contains("operator");
    let mut depth = 0i32;
    text[from..]
        .find(|c: char| {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                '<' if angles => depth += 1,
                '>' if angles => depth -= 1,
                _ => {}
            }
            depth <= 0 && c.is_whitespace()
        })
        .map_or(text.len(), |len| from + len)
}

/// The `{@inheritDoc}` tags in `line`, which starts at `start`.
fn inline_tags(line: &str, start: usize) -> Vec<CopyTag> {
    const TAG: &str = "{@inheritdoc";
    let lower = line.to_ascii_lowercase();
    lower
        .match_indices(TAG)
        .filter_map(|(at, _)| {
            let rest = &line[at + TAG.len()..];
            let len = rest.find('}')?;
            let name = &rest[..len];
            if in_code(&line[..at]) || !(name.is_empty() || name.starts_with(char::is_whitespace)) {
                return None;
            }
            let name = name.trim();
            Some(CopyTag {
                range: start + at..start + at + TAG.len() + len + 1,
                part: Part::All,
                target: (!name.is_empty()).then(|| name.to_owned()),
            })
        })
        .collect()
}

/// What `text`, an item's doc comment, gives the comment `own` for `part`:
/// the text to put where the tag is, and that to put at its end. Group tags
/// are left out, and so is what `own` says itself in the JSDoc style.
pub fn copied(
    text: &str,
    part: Part,
    own: &str,
    style: DocStyle,
    fences: bool,
) -> (String, String) {
    let (text, _) = take_groups(text, style, fences);
    let mut code = CodeBlocks::new(style, fences);
    // Its paragraphs, or its text and tags.
    let mut parts = vec![String::new()];
    for line in text.lines() {
        let in_code = code.holds(line);
        let after_tag = tags::text_after_tag(line, style).filter(|_| !in_code);
        if let Some(rest) = after_tag {
            code.holds(rest);
        }
        let first = parts.len() == 1;
        let new = match style {
            DocStyle::Jsdoc => after_tag.is_some(),
            // Nothing before its first section.
            _ if first && parts[0].trim().is_empty() => {
                after_tag.is_some()
                    && !matches!(
                        command(line.trim_start()),
                        Some("brief" | "short" | "details")
                    )
            }
            _ if in_code || !first => false,
            _ => line.trim().is_empty() || after_tag.is_some(),
        };
        if new {
            parts.push(String::new());
        }
        if let Some(part) = parts.last_mut() {
            part.push_str(line);
            part.push('\n');
        }
    }
    let first = parts.remove(0);
    if style != DocStyle::Jsdoc {
        let text = match part {
            Part::All => first + &parts.concat(),
            Part::Brief => first,
            Part::Details => parts.concat(),
        };
        return (text.trim_end().to_owned(), String::new());
    }
    let own = parse_in(own, style, fences);
    let has = |own: &[super::Entry], new: &[super::Entry]| {
        new.iter().all(|n| own.iter().any(|o| o.name == n.name))
    };
    parts.retain(|part| {
        let new = parse_in(part, style, fences);
        let remarks = command(part.trim_start()) == Some("remarks");
        remarks
            || (new.returns.is_some() && own.returns.is_none())
            || !has(&own.params, &new.params)
            || !has(&own.type_params, &new.type_params)
    });
    (
        first.trim_end().to_owned(),
        parts.concat().trim_end().to_owned(),
    )
}
