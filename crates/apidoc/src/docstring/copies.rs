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
/// `\copydetails name` start a line. In the JSDoc style, they are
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
        let indent = line.len() - line.trim_start().len();
        let tag = &line[indent..];
        if style == DocStyle::Doxygen {
            let part = match command(tag) {
                Some("copydoc") => Part::All,
                Some("copybrief") => Part::Brief,
                Some("copydetails") => Part::Details,
                _ => continue,
            };
            let (target, len) = target(tag);
            if let Some(target) = target {
                out.push(CopyTag {
                    range: start + indent..start + indent + len,
                    part,
                    target: Some(target.to_owned()),
                });
            }
        } else if tag.eq_ignore_ascii_case("@inheritdoc") {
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

/// The name after the command `tag` starts with, and where it ends:
/// parameters may hold spaces.
fn target(tag: &str) -> (Option<&str>, usize) {
    let name = tag.len() - tag.trim_start_matches(|c: char| !c.is_whitespace()).len();
    let from = name + (tag[name..].len() - tag[name..].trim_start().len());
    let mut depth = 0;
    let end = tag[from..]
        .find(|c: char| {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
            depth <= 0 && c.is_whitespace()
        })
        .map_or(tag.len(), |len| from + len);
    ((end > from).then(|| &tag[from..end]), end)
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
            let in_code = line[..at].matches('`').count() % 2 == 1;
            if in_code || !(name.is_empty() || name.starts_with(char::is_whitespace)) {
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
            _ if in_code || !first || parts[0].trim().is_empty() => false,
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
