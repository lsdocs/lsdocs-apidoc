//! Patterns of qualified names: `shapes.to_*`, `geo::io::**`.

/// A pattern of qualified names, written as the language writes them.
///
/// `*` stands for any characters within one part of a name, `**` for any
/// characters across parts; both may stand for none. The rest stands for
/// itself, case included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern(Vec<Token>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Token {
    Char(char),
    /// Between two parts of a name.
    Separator,
    /// `*`.
    Within,
    /// `**`.
    Across,
}

impl Pattern {
    /// Reads `text`, whose parts `separator` joins. An error says what is
    /// wrong with it.
    pub fn parse(text: &str, separator: &str) -> Result<Self, String> {
        if text.trim().is_empty() {
            return Err("an empty pattern".to_owned());
        }
        let mut tokens = Vec::new();
        let mut rest = text.trim();
        while let Some(c) = rest.chars().next() {
            if !separator.is_empty()
                && let Some(after) = rest.strip_prefix(separator)
            {
                tokens.push(Token::Separator);
                rest = after;
                continue;
            }
            let stars = rest.len() - rest.trim_start_matches('*').len();
            match stars {
                0 => tokens.push(Token::Char(c)),
                1 => tokens.push(Token::Within),
                2 => tokens.push(Token::Across),
                _ => return Err(format!("`{text}`: more than two `*` in a row")),
            }
            rest = &rest[stars.max(c.len_utf8())..];
        }
        Ok(Self(tokens))
    }

    /// Whether the qualified name `path`, all of it, fits the pattern.
    pub fn matches(&self, path: &[String]) -> bool {
        // A separator within a part (`Box<std::string>`) is characters.
        let mut name = Vec::new();
        for (i, part) in path.iter().enumerate() {
            if i > 0 {
                name.push(Token::Separator);
            }
            name.extend(part.chars().map(Token::Char));
        }
        // Which lengths of the name the pattern so far fits.
        let mut fits = vec![false; name.len() + 1];
        fits[0] = true;
        for token in &self.0 {
            match token {
                Token::Within | Token::Across => {
                    for i in 0..name.len() {
                        let crosses = *token == Token::Across || name[i] != Token::Separator;
                        fits[i + 1] |= fits[i] && crosses;
                    }
                }
                one => {
                    for i in (0..name.len()).rev() {
                        fits[i + 1] = fits[i] && name[i] == *one;
                    }
                    fits[0] = false;
                }
            }
        }
        fits[name.len()]
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn fits(pattern: &str, separator: &str, path: &[&str]) -> bool {
        let path: Vec<String> = path.iter().map(|p| (*p).to_owned()).collect();
        Pattern::parse(pattern, separator).unwrap().matches(&path)
    }

    #[test]
    fn patterns() {
        assert!(fits("shapes.to_*", ".", &["shapes", "to_px"]));
        assert!(fits("shapes.to_*", ".", &["shapes", "to_"]));
        assert!(!fits("shapes.to_*", ".", &["shapes", "sub", "to_px"]));
        assert!(!fits("shapes.to_*", ".", &["shapes", "to_px", "x"]));
        assert!(!fits("shapes.To_*", ".", &["shapes", "to_px"]));
        assert!(fits(
            "shapes.io.**",
            ".",
            &["shapes", "io", "Reader", "read"]
        ));
        assert!(!fits("shapes.io.**", ".", &["shapes", "io"]));
        assert!(fits("**.read", ".", &["shapes", "io", "Reader", "read"]));
        assert!(fits("*.*x*", ".", &["a", "xx"]));
        assert!(fits("geo::*", "::", &["geo", "Box<std::string>"]));
        assert!(!fits("geo::*", "::", &["geo", "Box", "size"]));
        assert!(fits("shapes", ".", &["shapes"]));
        assert!(!fits("shapes", ".", &["shapes", "x"]));
    }

    #[test]
    fn unreadable_patterns() {
        assert!(Pattern::parse(" ", ".").is_err());
        assert!(
            Pattern::parse("a.***", ".")
                .unwrap_err()
                .contains("`a.***`")
        );
    }
}
