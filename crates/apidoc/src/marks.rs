//! Names marked in text that is put together from pieces, for an extractor
//! that writes types and signatures itself: each piece carries what its
//! names stand for, and [`linked`] tells where they ended up.

use std::fmt::Display;

use crate::SignatureLink;

/// A marked name is `ID <id> NAME <name> END`: characters that stand for
/// nothing in any text.
const ID: char = '\u{fdd0}';
const NAME: char = '\u{fdd1}';
const END: char = '\u{fdd2}';

/// `name`, marked as what `id` says.
pub fn mark(id: impl Display, name: &str) -> String {
    format!("{ID}{id}{NAME}{name}{END}")
}

/// `text` without the marks of names.
pub fn plain(text: &str) -> String {
    linked(text, |_| None).0
}

/// `text` without the marks of names, and links where these are. `to` has
/// the target of a name and its role by its id; without one it is no link.
pub fn linked(
    text: &str,
    mut to: impl FnMut(&str) -> Option<(Vec<String>, String)>,
) -> (String, Vec<SignatureLink>) {
    let mut out = String::with_capacity(text.len());
    let mut links = Vec::new();
    let mut parts = text.split(ID);
    out.push_str(parts.next().unwrap_or_default());
    for part in parts {
        let marked = part
            .split_once(NAME)
            .and_then(|(id, rest)| Some((id, rest.split_once(END)?)));
        let Some((id, (name, rest))) = marked else {
            out.push_str(part);
            continue;
        };
        let start = out.len();
        out.push_str(name);
        if let (Ok(start), Ok(end)) = (u32::try_from(start), u32::try_from(out.len()))
            && let Some((target, role)) = to(id)
        {
            links.push(SignatureLink {
                at: [start, end],
                target,
                role,
            });
        }
        out.push_str(rest);
    }
    (out, links)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marked_names_become_links() {
        let text = format!(
            "fn f(\u{e9}: {}<{}>) -> {}",
            mark(7, "Vec"),
            mark("a", "T"),
            mark(7, "Vec")
        );
        let (shown, links) = linked(&text, |id| {
            (id == "7").then(|| (vec!["std".to_owned(), "Vec".to_owned()], "type".to_owned()))
        });
        assert_eq!(shown, "fn f(\u{e9}: Vec<T>) -> Vec");
        let names: Vec<&str> = links
            .iter()
            .map(|l| &shown[l.at[0] as usize..l.at[1] as usize])
            .collect();
        assert_eq!(names, ["Vec", "Vec"]);
        assert_eq!(links[0].target, ["std", "Vec"]);
        assert_eq!(links[0].role, "type");
        assert_eq!(plain(&text), shown);
    }

    #[test]
    fn stray_marks_are_dropped_or_kept() {
        assert_eq!(plain("a"), "a");
        assert_eq!(plain("a\u{fdd0}b"), "ab");
        assert_eq!(plain("a\u{fdd0}1\u{fdd1}b"), "a1\u{fdd1}b");
    }
}
