//! The `pages` setting.

use std::path::{Component, Path};

use lsdocs_apidoc::Item;
use serde_json::{Map, Value};

use crate::{Family, ItemPattern, Language};

/// Its keys, for messages.
const KEYS: &str = "`root`, `title`, `split`, `markup`, `templates`, `exclude`, `context`";

/// Which pages are generated, and how.
#[derive(Debug, Clone, Default)]
pub(crate) struct PageSettings {
    /// The directory of the pages in the source directory, empty for that
    /// itself; `None` generates none.
    pub root: Option<String>,
    /// The title of the page there.
    pub title: Option<String>,
    pub split: Split,
    pub markup: Markup,
    /// The directory of the project's templates.
    pub templates: Option<String>,
    pub exclude: Vec<Exclude>,
    /// What templates see as `context`.
    pub context: Map<String, Value>,
}

/// What has a page of its own.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Split {
    /// Each module.
    #[default]
    Module,
    /// The types in one too.
    Class,
    /// Everything in one too.
    Item,
}

impl Split {
    pub fn name(self) -> &'static str {
        match self {
            Self::Module => "module",
            Self::Class => "class",
            Self::Item => "item",
        }
    }
}

/// The markup of a page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Markup {
    #[default]
    Md,
    Rst,
}

impl Markup {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Md => "md",
            Self::Rst => "rst",
        }
    }
}

/// A pattern of `exclude`, read for each domain, with its separator.
#[derive(Debug, Clone)]
pub(crate) struct Exclude {
    pub text: String,
    by_domain: Vec<(String, ItemPattern)>,
}

impl Exclude {
    /// Whether it is of `item`, of `domain`, whose names besides its own are
    /// `others`.
    pub fn fits(&self, domain: &str, item: &Item, others: &[Vec<String>]) -> bool {
        self.by_domain
            .iter()
            .any(|(d, pattern)| d == domain && pattern.fits(item, others))
    }
}

impl PageSettings {
    /// Reads the table; what is wrong with it is the error.
    pub fn read<F: Family>(family: &F, table: &Map<String, Value>) -> Result<Self, String> {
        let mut out = Self::default();
        for (key, value) in table {
            let string = || {
                let text = value.as_str().map(str::to_owned);
                text.ok_or_else(|| format!("`pages`: `{key}` must be a string, not `{value}`"))
            };
            match key.as_str() {
                "root" => out.root = Some(read_root(&string()?)?),
                "title" => out.title = Some(string()?),
                "split" => {
                    out.split = match string()?.as_str() {
                        "module" => Split::Module,
                        "class" => Split::Class,
                        "item" => Split::Item,
                        other => {
                            return Err(format!(
                                "`pages`: `split` must be `module`, `class` or `item`, \
                                 not `{other}`"
                            ));
                        }
                    }
                }
                "markup" => {
                    out.markup = match string()?.as_str() {
                        "md" => Markup::Md,
                        "rst" => Markup::Rst,
                        other => {
                            return Err(format!(
                                "`pages`: `markup` must be `md` or `rst`, not `{other}`"
                            ));
                        }
                    }
                }
                "templates" => out.templates = Some(string()?),
                "exclude" => {
                    let texts: Option<Vec<&str>> = value
                        .as_array()
                        .and_then(|list| list.iter().map(Value::as_str).collect());
                    let texts = texts.ok_or_else(|| {
                        format!("`pages`: `exclude` must be a list of patterns, not `{value}`")
                    })?;
                    for text in texts {
                        out.exclude.push(read_pattern(family, text)?);
                    }
                }
                "context" => {
                    out.context = value.as_object().cloned().ok_or_else(|| {
                        format!("`pages`: `context` must be a table, not `{value}`")
                    })?;
                }
                _ => return Err(format!("`pages`: unknown key `{key}` (one of {KEYS})")),
            }
        }
        Ok(out)
    }
}

fn read_root(text: &str) -> Result<String, String> {
    let wrong = || format!("`pages`: `root` must be a path in the source directory, not `{text}`");
    if text.trim().is_empty() {
        return Err(wrong());
    }
    let path = text.replace('\\', "/");
    let mut parts = Vec::new();
    for part in Path::new(&path).components() {
        match part {
            Component::Normal(part) => parts.push(part.to_str().ok_or_else(wrong)?),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return Err(wrong()),
        }
    }
    Ok(parts.join("/"))
}

fn read_pattern<F: Family>(family: &F, text: &str) -> Result<Exclude, String> {
    let by_domain = family
        .languages()
        .iter()
        .map(|l| {
            let pattern =
                crate::read_pattern(l, text).map_err(|e| format!("`pages`: `exclude`: {e}"))?;
            Ok((l.domain().to_owned(), pattern))
        })
        .collect::<Result<_, String>>()?;
    Ok(Exclude {
        text: text.to_owned(),
        by_domain,
    })
}
