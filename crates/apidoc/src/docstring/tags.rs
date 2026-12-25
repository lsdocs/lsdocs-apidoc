//! The tag styles: Doxygen (`\param x`) and JSDoc or TSDoc (`@param x`).
//! Each is a table of tags over one splitter.

use super::{
    CodeBlocks, DocStyle, Docs, Entry, Example, block, fence, is_name, is_url, join_continued,
};

#[cfg(test)]
#[path = "tags_tests.rs"]
mod tests;

/// What a tag's text is.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Tag {
    Param,
    TypeParam,
    Attribute,
    Returns,
    ReturnValue,
    Yields,
    Raises,
    /// Body text, where it is.
    Body,
    /// A heading in the body, for the parser: the tag stays.
    Heading,
    Example,
    Default,
    Since,
    Deprecated,
    SeeAlso,
    /// A section of this title.
    Section(String),
    /// A section titled by the rest of the tag's line; without one, only a
    /// paragraph break.
    Titled,
    /// Shows nothing, nor does its text.
    Hidden,
    /// Shows nothing, and has no text but its line (and the lines of a
    /// type in braces it starts): what follows is body text.
    Modifier,
}

/// The section `name` titles, its first letter a capital.
fn titled(name: &str) -> Tag {
    let mut title = name.to_owned();
    if let Some(first) = title.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    Tag::Section(title)
}

/// Doxygen's section commands. Others are text, for the parser.
fn doxygen(name: &str) -> Option<Tag> {
    Some(match name {
        "param" => Tag::Param,
        "tparam" => Tag::TypeParam,
        "return" | "returns" | "result" => Tag::Returns,
        "retval" => Tag::ReturnValue,
        "throw" | "throws" | "exception" => Tag::Raises,
        "brief" | "short" | "details" => Tag::Body,
        "section" | "subsection" | "subsubsection" | "paragraph" => Tag::Heading,
        "pre" => Tag::Section("Precondition".into()),
        "post" => Tag::Section("Postcondition".into()),
        "note" | "warning" | "attention" | "remark" | "remarks" | "invariant" | "todo" | "bug"
        | "test" | "author" | "authors" | "version" | "date" | "copyright" => titled(name),
        "par" => Tag::Titled,
        "since" => Tag::Since,
        "deprecated" => Tag::Deprecated,
        "see" | "sa" => Tag::SeeAlso,
        _ => return None,
    })
}

/// The block tags of JSDoc and TSDoc. Others title a section.
fn jsdoc(name: &str) -> Tag {
    match name {
        "param" | "arg" | "argument" => Tag::Param,
        "typeParam" | "template" => Tag::TypeParam,
        "property" | "prop" => Tag::Attribute,
        "returns" | "return" => Tag::Returns,
        "yields" | "yield" => Tag::Yields,
        "throws" | "exception" => Tag::Raises,
        "description" | "desc" | "summary" | "classdesc" | "file" | "fileoverview" => Tag::Body,
        "example" => Tag::Example,
        "remarks" | "todo" | "author" | "version" | "license" | "copyright" => titled(name),
        "defaultValue" | "defaultvalue" | "default" => Tag::Default,
        "since" => Tag::Since,
        "deprecated" => Tag::Deprecated,
        "see" => Tag::SeeAlso,
        "privateRemarks" => Tag::Hidden,
        "public"
        | "protected"
        | "private"
        | "internal"
        | "package"
        | "hidden"
        | "ignore"
        | "access"
        | "alpha"
        | "beta"
        | "experimental"
        | "readonly"
        | "override"
        | "virtual"
        | "sealed"
        | "abstract"
        | "static"
        | "async"
        | "generator"
        | "eventProperty"
        | "decorator"
        | "function"
        | "func"
        | "method"
        | "class"
        | "constructor"
        | "interface"
        | "enum"
        | "namespace"
        | "module"
        | "packageDocumentation"
        | "constant"
        | "const"
        | "member"
        | "var"
        | "type"
        | "typedef"
        | "callback"
        | "name"
        | "memberof"
        | "exports"
        | "global"
        | "inner"
        | "instance"
        | "kind" => Tag::Modifier,
        _ => Tag::Section(name.to_owned()),
    }
}

/// The tag `line` starts with, and the rest of the line.
fn tag(line: &str, style: DocStyle) -> Option<(Tag, &str)> {
    let line = line.trim_start();
    let doxygen_style = style == DocStyle::Doxygen;
    let rest = line
        .strip_prefix('@')
        .or_else(|| line.strip_prefix('\\').filter(|_| doxygen_style))?;
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    let (name, rest) = rest.split_at(end);
    if name.is_empty() {
        return None;
    }
    if doxygen_style {
        return doxygen(name).map(|tag| (tag, rest));
    }
    // Not `@angular/core` or `@Injectable()`.
    (rest.is_empty() || rest.starts_with(|c: char| c.is_whitespace() || c == '{'))
        .then(|| (jsdoc(name), rest))
}

/// The rest of `line` if it starts with a tag of `style`.
pub(super) fn text_after_tag(line: &str, style: DocStyle) -> Option<&str> {
    super::has_tags(style)
        .then(|| tag(line, style))
        .flatten()
        .map(|(_, rest)| rest)
}

/// Where the lines being read go.
enum Into {
    /// Body text; `true` goes on with its last part.
    Body(bool),
    /// The last tag's text.
    Tag,
    /// Nowhere, while a modifier's braces are open this deep.
    Modifier(i32),
}

/// `depth` after the braces in `text`.
fn braces(depth: i32, text: &str) -> i32 {
    text.chars().fold(depth, |depth, c| match c {
        '{' => depth + 1,
        '}' => depth - 1,
        _ => depth,
    })
}

/// Splits `text` by the tags of `style`. `fences` is whether its markup has
/// fenced code blocks: tags in code are text.
pub(super) fn parse(text: &str, style: DocStyle, fences: bool) -> Docs {
    let doxygen_style = style == DocStyle::Doxygen;
    let mut code = CodeBlocks::new(style, fences);
    // The body in runs of consecutive lines.
    let mut body: Vec<Vec<&str>> = Vec::new();
    let mut tagged: Vec<(Tag, Vec<&str>)> = Vec::new();
    // The number of the first line of each.
    let mut starts: Vec<usize> = Vec::new();
    let mut into = Into::Body(false);
    for (number, line) in text.lines().enumerate() {
        let in_code = code.holds(line);
        let tag = tag(line, style).filter(|_| {
            // A decorator in an example's code; no tag starts so.
            let in_example =
                matches!(into, Into::Tag) && matches!(tagged.last(), Some((Tag::Example, _)));
            !in_code && !(in_example && is_capitalized(line))
        });
        if let Some((tag, rest)) = tag {
            // The tag's own line may open a code block.
            code.holds(rest);
            into = match tag {
                Tag::Body => {
                    body.push(vec![rest]);
                    Into::Body(true)
                }
                Tag::Heading => {
                    body.push(vec![line]);
                    Into::Body(true)
                }
                Tag::Modifier => match braces(0, rest) {
                    depth if depth > 0 => Into::Modifier(depth),
                    _ => Into::Body(false),
                },
                Tag::Titled if rest.trim().is_empty() => {
                    if let (Into::Tag, Some((_, lines))) = (&into, tagged.last_mut()) {
                        lines.push("");
                        Into::Tag
                    } else {
                        Into::Body(false)
                    }
                }
                tag => {
                    tagged.push((tag, vec![rest]));
                    starts.push(number);
                    Into::Tag
                }
            };
            continue;
        }
        match &mut into {
            Into::Tag
                if doxygen_style
                    && !in_code
                    && line.trim().is_empty()
                    && !tagged.last().is_some_and(untold) =>
            {
                into = Into::Body(false);
            }
            Into::Tag => {
                if let Some((_, lines)) = tagged.last_mut() {
                    lines.push(line);
                }
            }
            Into::Modifier(depth) => {
                *depth = braces(*depth, line);
                if *depth <= 0 {
                    into = Into::Body(false);
                }
            }
            Into::Body(go_on) => {
                if *go_on && let Some(part) = body.last_mut() {
                    part.push(line);
                } else {
                    body.push(vec![line]);
                    *go_on = true;
                }
            }
        }
    }
    let mut docs = Docs::default();
    for ((tag, lines), start) in tagged.into_iter().zip(starts) {
        add(&mut docs, tag, &lines, style);
        // Those it added.
        let end = start + lines.len();
        docs.see_also_lines
            .resize(docs.see_also.len(), (start, end));
    }
    let mut parts: Vec<String> = body.iter().map(|lines| block(lines)).collect();
    parts.retain(|p| !p.is_empty());
    docs.body = parts.join("\n\n");
    if parts.len() > 1 {
        docs.body_parts = parts;
    }
    docs
}

/// Whether the tag `line` starts with has a capital first letter.
fn is_capitalized(line: &str) -> bool {
    line.trim_start()
        .chars()
        .nth(1)
        .is_some_and(|c| c.is_ascii_uppercase())
}

/// Whether a tag is a titled section with no text yet: it may start after
/// a blank line.
fn untold((tag, lines): &(Tag, Vec<&str>)) -> bool {
    *tag == Tag::Titled && lines.iter().skip(1).all(|l| l.trim().is_empty())
}

/// Adds a tag's text to `docs`: `lines`, the first the rest of its own.
fn add(docs: &mut Docs, tag: Tag, lines: &[&str], style: DocStyle) {
    let raw = join_continued(lines);
    // `- text`, unless it is a list.
    let is_item = |line: &str| undashed(line) != line.trim();
    let is_list = lines.iter().skip(1).any(|l| is_item(l));
    let raw = if is_list {
        raw
    } else {
        without_dash(raw, lines)
    };
    // Doxygen gives no types.
    let typed = |text: &str| {
        if style == DocStyle::Jsdoc {
            braced_type(text)
        } else {
            (None, text.trim().to_owned())
        }
    };
    let value = |text: &str| {
        let (ty, text) = typed(text);
        let text = match ty {
            Some(_) if !is_list => undashed(&text).to_owned(),
            _ => text,
        };
        Entry {
            ty,
            text,
            ..Entry::default()
        }
    };
    match tag {
        Tag::Param if style == DocStyle::Doxygen => docs.params.push(joint(directed(&raw))),
        Tag::Param => docs.params.push(jsdoc_entry(&raw)),
        Tag::TypeParam if style == DocStyle::Doxygen => docs.type_params.push(named(&raw)),
        Tag::TypeParam => docs.type_params.push(several(jsdoc_entry(&raw))),
        Tag::Attribute => docs.attributes.push(jsdoc_entry(&raw)),
        Tag::Returns => add_value(&mut docs.returns, value(&raw)),
        Tag::Yields => add_value(&mut docs.yields, value(&raw)),
        Tag::ReturnValue => docs.return_values.push(named(&raw)),
        Tag::Raises => {
            let entry = value(&raw);
            docs.raises.push(if entry.ty.is_some() {
                entry
            } else {
                let Entry { name, text, .. } = named(&entry.text);
                if name.as_deref().is_some_and(starts_a_sentence) {
                    docs.raises.push(entry);
                    return;
                }
                Entry {
                    ty: name.filter(|n| !n.is_empty()),
                    text,
                    ..Entry::default()
                }
            });
        }
        Tag::Example => docs.examples.extend(example(lines)),
        Tag::Default => docs.default = Some(raw).filter(|d| !d.is_empty()),
        Tag::Since => match &mut docs.since {
            _ if raw.is_empty() => {}
            Some(since) => {
                since.push_str(", ");
                since.push_str(&raw);
            }
            since => *since = Some(raw),
        },
        Tag::Deprecated => add_text(docs.deprecated.get_or_insert_default(), &raw),
        Tag::SeeAlso => docs.see_also.extend(related(&raw)),
        Tag::Section(title) => docs.sections.push((title, raw)),
        Tag::Titled => {
            let title = lines.first().map_or("", |t| t.trim()).to_owned();
            docs.sections
                .push((title, block(lines.get(1..).unwrap_or_default())));
        }
        Tag::Body | Tag::Heading | Tag::Hidden | Tag::Modifier => {}
    }
}

/// `raw`, a tag's text, without the hyphen on the tag's own line.
fn without_dash(raw: String, lines: &[&str]) -> String {
    let on_own_line = lines.first().is_some_and(|l| !l.trim().is_empty());
    if on_own_line {
        undashed(&raw).to_owned()
    } else {
        raw
    }
}

/// Whether `word` starts a sentence about an exception (`@throws If ...`)
/// and is not its type.
fn starts_a_sentence(word: &str) -> bool {
    const WORDS: [&str; 16] = [
        "a", "an", "any", "as", "at", "by", "for", "if", "in", "on", "the", "this", "unless",
        "when", "whenever", "will",
    ];
    WORDS.iter().any(|w| w.eq_ignore_ascii_case(word))
}

/// `entry`, whose name may be several without spaces (`\param a,b Both.`).
fn joint(mut entry: Entry) -> Entry {
    if let Some(name) = &mut entry.name {
        let names: Vec<&str> = name.split(',').filter(|n| !n.is_empty()).collect();
        *name = names.join(", ");
    }
    entry
}

/// What a "see also" names: each of a list of names and URLs, or else the
/// whole text.
pub(super) fn related(text: &str) -> Vec<String> {
    let text = text.trim();
    let mut parts = Vec::new();
    let (mut depth, mut from) = (0usize, 0);
    for (at, c) in text.char_indices() {
        match c {
            '(' => depth += 1,
            '<' if !text[..at].trim_end_matches('<').ends_with("operator") => depth += 1,
            ')' | '>' => depth = depth.saturating_sub(1),
            // A URL may hold one.
            ',' if depth == 0
                && !(text[from..at].contains("://")
                    && text[at + 1..].starts_with(|c: char| !c.is_whitespace())) =>
            {
                parts.push(&text[from..at]);
                from = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&text[from..]);
    let parts: Vec<&str> = parts
        .into_iter()
        .map(|p| p.trim().trim_end_matches('.'))
        .filter(|p| !p.is_empty())
        .collect();
    let is_token = |p: &str| p.contains('\u{E000}') && !p.contains(char::is_whitespace);
    if parts.iter().all(|p| is_name(p) || is_url(p) || is_token(p)) {
        parts.into_iter().map(str::to_owned).collect()
    } else {
        vec![text.to_owned()]
    }
}

/// Adds `more` to `text`, as a paragraph of its own.
fn add_text(text: &mut String, more: &str) {
    if !text.is_empty() && !more.is_empty() {
        text.push_str("\n\n");
    }
    text.push_str(more);
}

/// Adds a value to what is documented of it: a function may have a tag
/// for each case.
fn add_value(documented: &mut Option<Entry>, value: Entry) {
    let Some(entry) = documented else {
        *documented = Some(value);
        return;
    };
    match (&mut entry.ty, value.ty) {
        (Some(ty), Some(other)) if *ty != other => {
            ty.push_str(" | ");
            ty.push_str(&other);
        }
        (ty @ None, other) => *ty = other,
        _ => {}
    }
    add_text(&mut entry.text, &value.text);
}

/// `entry`, whose name may be the first of several with commas between
/// them (`@template T, U`): its name is then all of them.
fn several(mut entry: Entry) -> Entry {
    let Some(name) = &mut entry.name else {
        return entry;
    };
    let mut text = entry.text.as_str();
    while name.ends_with(',') || text.starts_with(',') {
        let rest = text.trim_start_matches(',').trim_start();
        let (next, rest) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        if next.is_empty() {
            break;
        }
        if !name.ends_with(',') {
            name.push(',');
        }
        name.push_str(next);
        text = rest.trim_start();
    }
    let names: Vec<&str> = name
        .split(',')
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .collect();
    *name = names.join(", ");
    entry.text = undashed(text).to_owned();
    entry
}

/// The text inside the bracket `text` starts with, and the text after its
/// closing one.
fn bracketed(text: &str, open: char, close: char) -> Option<(&str, &str)> {
    let mut depth = 0usize;
    for (at, c) in text.char_indices() {
        if c == open {
            depth += 1;
        } else if c == close && depth > 0 {
            depth -= 1;
            if depth == 0 {
                return Some((&text[open.len_utf8()..at], &text[at + close.len_utf8()..]));
            }
        }
        if depth == 0 {
            return None;
        }
    }
    None
}

/// `{type} rest`: the type, its braces balanced, and the rest.
fn braced_type(text: &str) -> (Option<String>, String) {
    match bracketed(text, '{', '}') {
        Some((ty, rest)) => (Some(ty.trim().to_owned()), rest.trim().to_owned()),
        None => (None, text.trim().to_owned()),
    }
}

/// `name text`, or `name - text`.
fn named(text: &str) -> Entry {
    let text = text.trim_start();
    let (name, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    Entry {
        name: Some(name.to_owned()),
        text: undashed(rest).to_owned(),
        ..Entry::default()
    }
}

/// `text` without the hyphen TSDoc puts before a description.
fn undashed(text: &str) -> &str {
    let text = text.trim();
    text.strip_prefix('-')
        .filter(|rest| rest.starts_with(char::is_whitespace))
        .map_or(text, str::trim_start)
}

/// A Doxygen parameter: `[in,out] name text`.
fn directed(text: &str) -> Entry {
    let text = text.trim_start();
    let direction = |written: &str| {
        let written = written.to_ascii_lowercase();
        let (mut read, mut write) = (false, false);
        for word in written.split([',', '/', ' ', '\t']) {
            match word {
                "in" => read = true,
                "out" => write = true,
                "inout" => (read, write) = (true, true),
                "" => {}
                _ => return None,
            }
        }
        match (read, write) {
            (true, true) => Some("in, out"),
            (true, false) => Some("in"),
            (false, true) => Some("out"),
            (false, false) => None,
        }
    };
    if let Some((written, rest)) = bracketed(text, '[', ']')
        && let Some(direction) = direction(written)
    {
        return Entry {
            direction: Some(direction.to_owned()),
            ..named(rest)
        };
    }
    named(text)
}

/// A JSDoc parameter: `{type} name text`, its name `[name]` or
/// `[name=default]` if it is optional (or its type `type=`).
fn jsdoc_entry(text: &str) -> Entry {
    let (ty, rest) = braced_type(text.trim_start());
    let (ty, marked) = match ty {
        Some(ty) => match ty.strip_suffix('=') {
            Some(inner) => (Some(inner.trim_end().to_owned()), true),
            None => (Some(ty), false),
        },
        None => (None, false),
    };
    let entry = match bracketed(&rest, '[', ']') {
        Some((inner, rest)) => {
            let (name, default) = match inner.split_once('=') {
                Some((name, default)) => (name, Some(default.trim().to_owned())),
                None => (inner, None),
            };
            Entry {
                name: Some(name.trim().to_owned()),
                text: undashed(rest).to_owned(),
                optional: true,
                default: default.filter(|d| !d.is_empty()),
                ..Entry::default()
            }
        }
        None => named(&rest),
    };
    Entry {
        ty,
        optional: entry.optional || marked,
        ..entry
    }
}

/// An example. One holding a fence is markup, and the text on the tag's
/// line its title (TSDoc's rule); one without is code (JSDoc's). A
/// `<caption>` is the title of either.
fn example(lines: &[&str]) -> Option<Example> {
    let (first, rest) = lines.split_first()?;
    let first = first.trim();
    let caption = first
        .strip_prefix("<caption>")
        .and_then(|r| r.split_once("</caption>"));
    let (title, first) = match caption {
        Some((title, after)) => (Some(title.trim()), after.trim()),
        None => (None, first),
    };
    let is_fence = |line: &str| fence(line.trim_start()).is_some();
    let code = !is_fence(first) && !rest.iter().any(|l| is_fence(l));
    // Text before the fence on the tag's own line.
    let (title, first) = if !code && title.is_none() && !is_fence(first) {
        (Some(first), "")
    } else {
        (title, first)
    };
    let mut lines = vec![first];
    lines.extend(rest);
    let text = join_continued(&lines);
    (!text.is_empty()).then(|| Example {
        title: title.filter(|t| !t.is_empty()).map(str::to_owned),
        text,
        code,
    })
}
