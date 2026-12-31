//! Where an item's own name is in its signature.

use lsdocs_apidoc::SignatureLink;

/// A search for an item's own name in its signature. A name may be there
/// more than once: as the scope the item is in, a keyword, a type or a
/// parameter.
#[derive(Clone, Copy, Debug)]
pub struct OwnName<'a> {
    /// The signature, as shown.
    pub signature: &'a str,
    /// The item's name, the last part of its path. The signature may have
    /// other spaces in it (`Vec< bool >`, `operator ==`).
    pub name: &'a str,
    /// What is between a scope and a name in it (`::`).
    pub separators: &'a [&'a str],
    /// The names of other items.
    pub links: &'a [SignatureLink],
    /// Whether the signature first names what the item is a re-export of
    /// (`use a::x as x`), so that its own name is the last.
    pub is_reexport: bool,
}

impl OwnName<'_> {
    /// The bytes of the name, from start to end; several if there are links
    /// in it (`operator Box`), which are left out. Empty if it is not there.
    #[must_use]
    pub fn find(&self) -> Vec<[u32; 2]> {
        let found = self.whole();
        let Some([start, end]) = found else {
            return Vec::new();
        };
        let mut inner: Vec<[usize; 2]> = self
            .links()
            .filter(|&[from, to]| start <= from && to <= end)
            .collect();
        inner.sort_unstable();
        inner.push([end, end]);
        let mut out = Vec::new();
        let mut at = start;
        for [from, to] in inner {
            let piece = self.signature.get(at..from).unwrap_or_default();
            let from = at + piece.len() - piece.trim_start().len();
            let range = [from, from + piece.trim().len()];
            if let [Ok(from), Ok(to)] = range.map(u32::try_from)
                && from < to
            {
                out.push([from, to]);
            }
            at = at.max(to);
        }
        out
    }

    fn whole(&self) -> Option<[usize; 2]> {
        let all: Vec<[usize; 2]> = self
            .signature
            .char_indices()
            .filter_map(|(start, _)| Some([start, start + self.at(start)?]))
            .filter(|&range| !self.is_linked(range))
            .collect();
        // One that looks like something else is it if there is no other.
        let own = || all.iter().filter(|&&range| self.is_own(range));
        let (first, last) = (own().next(), own().next_back());
        match self.is_reexport {
            true => last.or(all.last()),
            // One in brackets is of a type or a parameter, but in
            // `void (*handler)(int handler)`.
            false => own()
                .find(|&&[start, _]| is_outside(&self.signature[..start]))
                .or(first)
                .or(all.first()),
        }
        .copied()
    }

    fn links(&self) -> impl Iterator<Item = [usize; 2]> {
        self.links
            .iter()
            .map(|link| link.at.map(|at| at as usize))
            .filter(|&[from, to]| from < to && self.signature.get(from..to).is_some())
    }

    /// Whether the text at `range` is a link, or in one. (One in the name is
    /// the type a conversion is to.)
    fn is_linked(&self, [start, end]: [usize; 2]) -> bool {
        self.links().any(|[from, to]| {
            let is_inside = start <= from && to <= end && [start, end] != [from, to];
            from < end && start < to && !is_inside
        })
    }

    /// How long the name is at `start`, if it is there as a whole word.
    fn at(&self, start: usize) -> Option<usize> {
        let (before, text) = self.signature.split_at_checked(start)?;
        let length = length(text, self.name)?;
        let is_part = self.name.starts_with(is_word) && before.ends_with(is_word)
            || self.name.ends_with(is_word) && text[length..].starts_with(is_word);
        (!is_part).then_some(length)
    }

    /// Whether the name at a range is not a scope, a keyword, or in a string.
    fn is_own(&self, [start, end]: [usize; 2]) -> bool {
        let (before, after) = (&self.signature[..start], &self.signature[end..]);
        if before.trim_end().ends_with("#define") {
            return true;
        }
        let is_scope = self.in_scope(after).is_some()
            || is_in_arguments(before) && self.are_arguments_of_scope(after);
        let is_quoted = before.matches('"').count() % 2 == 1;
        // `export { a } from "b"`, of an `a` called `from`.
        let is_from = self.is_reexport && after.trim_start().starts_with(['"', '\'']);
        !(is_scope
            || is_quoted
            || is_from
            || before.ends_with('@')
            || self.is_keyword(before, after)
            || !self.is_reexport && self.is_before_name(after))
    }

    /// Whether the name is a keyword between `before` and `after`: `async`
    /// in `async function async()`, `enum` in `enum (key) enum`.
    fn is_keyword(&self, before: &str, after: &str) -> bool {
        let rest = after.trim_start();
        if before.is_empty() && self.name == "enum" && rest.starts_with('(') {
            return true;
        }
        let word = &rest[..rest.len() - rest.trim_start_matches(is_word).len()];
        KEYWORDS.contains(&self.name)
            && rest.len() < after.len()
            && !word.is_empty()
            && !AFTER_NAMES.contains(&word)
    }

    /// Whether `after` follows something in the arguments of a scope: `x` in
    /// `a<x>::b`.
    fn are_arguments_of_scope(&self, after: &str) -> bool {
        let mut depth = 0usize;
        let mut last = ' ';
        for (at, c) in after.char_indices() {
            match c {
                '<' => depth += 1,
                '>' if matches!(last, '-' | '=') => {}
                '>' if depth > 0 => depth -= 1,
                '>' if self.in_scope(&after[at + 1..]).is_some() => return true,
                _ => {}
            }
            last = c;
        }
        false
    }

    /// Whether `after`, what follows a name, is the name again, maybe with
    /// its scope: `property property`, `async m.async`.
    fn is_before_name(&self, after: &str) -> bool {
        let mut rest = after.trim_start();
        if rest.len() == after.len() {
            return false;
        }
        loop {
            let start = self.signature.len() - rest.len();
            if self.at(start).is_some() {
                return true;
            }
            let word = rest.trim_start_matches(is_word);
            match self.in_scope(word) {
                Some(name) if word.len() < rest.len() => rest = name,
                _ => return false,
            }
        }
    }

    /// What is in the scope that `after` follows, if it is one: `x` of
    /// `::x` and `<T>::x`.
    fn in_scope<'t>(&self, after: &'t str) -> Option<&'t str> {
        let after = after_arguments(after);
        self.separators
            .iter()
            .filter_map(|separator| after.strip_prefix(separator))
            .find(|name| name.starts_with(|c| is_word(c) || c == '~'))
    }
}

/// Words that may be before a name, in any of the languages.
const KEYWORDS: &[&str] = &[
    "abstract",
    "accessor",
    "alias",
    "async",
    "class",
    "classmethod",
    "const",
    "constexpr",
    "crate",
    "declare",
    "default",
    "enum",
    "explicit",
    "export",
    "extern",
    "final",
    "fn",
    "function",
    "get",
    "inline",
    "interface",
    "let",
    "local",
    "mod",
    "module",
    "mut",
    "namespace",
    "override",
    "package",
    "private",
    "property",
    "protected",
    "pub",
    "public",
    "readonly",
    "set",
    "static",
    "staticmethod",
    "struct",
    "trait",
    "type",
    "typedef",
    "union",
    "unsafe",
    "use",
    "using",
    "var",
    "virtual",
    "volatile",
];

/// Whether what follows `before` is in `<>`.
fn is_in_arguments(before: &str) -> bool {
    let mut depth = 0usize;
    let mut last = ' ';
    for c in before.chars() {
        match c {
            '<' => depth += 1,
            '>' if !matches!(last, '-' | '=') => depth = depth.saturating_sub(1),
            _ => {}
        }
        last = c;
    }
    depth > 0
}

/// Whether what follows `before` is in no brackets.
fn is_outside(before: &str) -> bool {
    let (mut brackets, mut angles, mut last) = (0usize, 0usize, ' ');
    for c in before.chars() {
        match c {
            '(' | '[' => brackets += 1,
            ')' | ']' => brackets = brackets.saturating_sub(1),
            // `<` may also compare in the others.
            '<' if brackets == 0 => angles += 1,
            '>' if brackets == 0 && !matches!(last, '-' | '=') => {
                angles = angles.saturating_sub(1);
            }
            _ => {}
        }
        last = c;
    }
    brackets == 0 && angles == 0
}

/// Words that may be after a name.
const AFTER_NAMES: &[&str] = &[
    "as",
    "extends",
    "final",
    "for",
    "from",
    "implements",
    "in",
    "is",
    "where",
];

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// How much of `text` is `name`, which it starts with. There may be spaces
/// in either that are not in the other, but not in or for lack of a word.
fn length(text: &str, name: &str) -> Option<usize> {
    let mut rest = text;
    let mut last: Option<char> = None;
    for part in name.split_whitespace() {
        for (i, c) in part.char_indices() {
            // A name starts where it is looked for.
            let next = match last {
                None => rest,
                Some(_) => rest.trim_start(),
            };
            let is_spaced = next.len() < rest.len();
            let in_word = is_word(c) && last.is_some_and(is_word);
            let is_right = match last {
                None => true,
                Some(_) => !in_word || is_spaced == (i == 0),
            };
            rest = next.strip_prefix(c).filter(|_| is_right)?;
            last = Some(c);
        }
    }
    last.map(|_| text.len() - rest.len())
}

/// `text` without the arguments in `<>` it starts with, if any.
fn after_arguments(text: &str) -> &str {
    if !text.starts_with('<') {
        return text;
    }
    let mut depth = 0usize;
    for (at, c) in text.char_indices() {
        match c {
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth == 0 {
            return &text[at + 1..];
        }
    }
    text
}
