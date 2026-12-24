//! The templates of generated pages: the project's, and those built in.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use minijinja::value::{Kwargs, Serde, Value};
use minijinja::{AutoEscape, Environment, Error, ErrorKind, UndefinedBehavior, context};

use unicode_width::UnicodeWidthStr;

use crate::pages::layout::{Page, PageKind};
use crate::pages::model::{self, ItemValue, Model, PageValue};
use crate::pages::settings::{Markup, PageSettings};
use crate::syntax::style_named;
use crate::{Family, Vocabulary, article, language_of};

/// What the name of a built-in template starts with.
const BUILTIN: &str = "builtin/";

macro_rules! builtin {
    ($($name:literal),*) => {
        &[$(($name, include_str!(concat!("templates/", $name)))),*]
    };
}

const BUILTINS: &[(&str, &str)] = builtin!(
    "index.md.jinja",
    "index.rst.jinja",
    "module.md.jinja",
    "module.rst.jinja",
    "header.md.jinja",
    "header.rst.jinja",
    "item.md.jinja",
    "item.rst.jinja"
);

/// The templates of a project.
pub(crate) struct Templates {
    env: Environment<'static>,
    /// The directory of the project's own, as the settings have it.
    dir: Option<String>,
    /// Those in it.
    own: BTreeSet<String>,
    settings: PageSettings,
}

/// The template a page is made from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Chosen {
    name: String,
    pub markup: Markup,
}

/// The project's name and version, for templates.
#[derive(Debug, Clone, Default)]
pub(crate) struct Project {
    pub name: Option<String>,
    pub version: Option<String>,
}

impl Templates {
    /// Reads the templates of the project in the directory `root`. One that
    /// does not compile is the error.
    pub fn load(settings: &PageSettings, root: &Path) -> Result<Self, String> {
        let mut env = Environment::new();
        env.set_undefined_behavior(UndefinedBehavior::Strict);
        env.set_auto_escape_callback(|_| AutoEscape::None);
        env.add_filter("underline", underline);
        let mut out = Self {
            env,
            dir: settings.templates.clone(),
            own: BTreeSet::new(),
            settings: settings.clone(),
        };
        for (name, text) in BUILTINS {
            let name = format!("{BUILTIN}{name}");
            let added = out.env.add_template_owned(name, *text);
            added.map_err(|e| out.message(&e))?;
        }
        if let Some(dir) = &settings.templates {
            let mut found = Vec::new();
            find(&root.join(dir), "", &mut found)
                .map_err(|e| format!("`pages`: `templates`: cannot read `{dir}`: {e}"))?;
            for (name, text) in found {
                let added = out.env.add_template_owned(name.clone(), text);
                added.map_err(|e| out.message(&e))?;
                out.own.insert(name);
            }
        }
        Ok(out)
    }

    /// The template of `page`: the first of the project's own for what it
    /// is about, the finest first, in either markup, else the built-in one.
    pub fn choose<F: Family>(&self, family: &F, page: &Page<'_>) -> Chosen {
        for name in names(family, page) {
            for markup in self.markups() {
                let name = file(&name, markup);
                if self.own.contains(&name) {
                    return Chosen { name, markup };
                }
            }
        }
        let markup = self.settings.markup;
        let kind = match page.kind {
            PageKind::Index => "index",
            PageKind::Module => "module",
            PageKind::Header => "header",
            PageKind::Item => "item",
        };
        Chosen {
            name: format!("{BUILTIN}{}", file(kind, markup)),
            markup,
        }
    }

    /// The configured markup, then the other.
    fn markups(&self) -> [Markup; 2] {
        match self.settings.markup {
            Markup::Md => [Markup::Md, Markup::Rst],
            Markup::Rst => [Markup::Rst, Markup::Md],
        }
    }

    /// The files `pages` are made from, those not there but looked for
    /// included, relative to the project directory.
    pub fn files<F: Family>(&self, family: &F, pages: &[Page<'_>]) -> BTreeSet<String> {
        let mut out = self.own.clone();
        for name in pages.iter().flat_map(|page| names(family, page)) {
            out.extend(self.markups().map(|markup| file(&name, markup)));
        }
        let dir = self.dir.as_deref();
        dir.map_or_else(BTreeSet::new, |dir| {
            out.iter().map(|name| in_dir(dir, name)).collect()
        })
    }

    /// The path of the template `name`, for messages.
    pub fn path(&self, chosen: &Chosen) -> String {
        self.path_of(&chosen.name)
    }

    fn path_of(&self, name: &str) -> String {
        match &self.dir {
            Some(dir) if !name.starts_with(BUILTIN) => in_dir(dir, name),
            _ => name.to_owned(),
        }
    }

    /// The text of the page at `at` in `model`.
    pub fn render(
        &self,
        chosen: &Chosen,
        model: &Arc<Model>,
        at: usize,
        project: &Project,
    ) -> Result<String, String> {
        let Some(page) = model.pages.get(at) else {
            return Err("no such page".to_owned());
        };
        // The functions are for this page, in templates it imports too.
        let mut env = self.env.clone();
        let markup = chosen.markup;
        env.add_function("auto", move |item: Value, options: Kwargs| {
            auto(markup, &item, &options)
        });
        env.add_function("code", move |text: String| code(markup, &text));
        env.add_function("text", move |text: String| plain(markup, &text));
        let from = page.source.clone();
        env.add_function("link", move |page: Value| link(markup, &from, &page));
        let values = context! {
            title => &page.title,
            item => model::item(model, page.item),
            members => model::items(model, &page.members),
            pages => model::pages(model, &page.below),
            split => self.settings.split.name(),
            domain => page.domain.clone(),
            project => context! {
                name => project.name.clone(),
                version => project.version.clone(),
            },
            context => Value::from(Serde(&self.settings.context)),
        };
        env.get_template(&chosen.name)
            .and_then(|template| template.render(values))
            .map_err(|e| self.message(&e))
    }

    /// `error`, at the template and line it is about.
    fn message(&self, error: &Error) -> String {
        // One in an included template has the place in its source.
        let mut at = error;
        while let Some(inner) = std::error::Error::source(at).and_then(|e| e.downcast_ref()) {
            at = inner;
        }
        let text = match at.detail() {
            Some(detail) => format!("{}: {detail}", at.kind()),
            None => at.kind().to_string(),
        };
        match (at.name(), at.line()) {
            (Some(name), Some(line)) => format!("{}:{line}: {text}", self.path_of(name)),
            (Some(name), None) => format!("{}: {text}", self.path_of(name)),
            _ => text,
        }
    }
}

fn in_dir(dir: &str, name: &str) -> String {
    format!("{}/{name}", dir.trim_end_matches(['/', '\\']))
}

fn file(name: &str, markup: Markup) -> String {
    format!("{name}.{}.jinja", markup.extension())
}

/// The names, without the markup, of the templates for `page`, the finest
/// first.
fn names<F: Family>(family: &F, page: &Page<'_>) -> Vec<String> {
    let mut out = Vec::new();
    let mut add = |name: String| {
        if !out.contains(&name) {
            out.push(name);
        }
    };
    let language = page.domain.as_deref().and_then(|d| language_of(family, d));
    if let (Some(domain), Some(item), Some(language)) = (&page.domain, page.item, language) {
        let vocabulary: Vocabulary = crate::Language::vocabulary(language);
        if let Some(construct) = vocabulary.construct_of(item) {
            add(format!("{domain}/{}", construct.name));
            add(construct.name.clone());
        }
        if page.kind != PageKind::Header
            && let Some(generic) = vocabulary.constructs.iter().find(|c| c.kind == item.kind)
        {
            add(generic.name.clone());
        }
    }
    match page.kind {
        PageKind::Index => {
            if let Some(domain) = &page.domain {
                add(format!("{domain}/index"));
            }
            add("index".to_owned());
        }
        PageKind::Module => {
            add("module".to_owned());
            add("item".to_owned());
        }
        PageKind::Header => add("header".to_owned()),
        PageKind::Item => add("item".to_owned()),
    }
    out
}

/// The templates in `dir` and the directories in it, by their paths there.
fn find(dir: &Path, prefix: &str, out: &mut Vec<(String, String)>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        let path = entry.path();
        if path.is_dir() {
            find(&path, &format!("{name}/"), out)?;
        } else if name.ends_with(".jinja") {
            let text = std::fs::read_to_string(&path)
                .map_err(|e| std::io::Error::new(e.kind(), format!("{name}: {e}")))?;
            out.push((name, text));
        }
    }
    Ok(())
}

/// `text` with a line of `with` as long below it.
fn underline(text: String, with: String) -> String {
    format!("{text}\n{}", with.repeat(text.width()))
}

fn wrong(message: impl Into<String>) -> Error {
    Error::new(ErrorKind::InvalidOperation, message.into())
}

/// `text` as inline code, whatever is in it.
fn code(markup: Markup, text: &str) -> String {
    match markup {
        Markup::Md => {
            let longest = text.split(|c| c != '`').map(str::len).max();
            let fence = "`".repeat(longest.unwrap_or_default() + 1);
            // One space on each side is no part of the code.
            let edge = |c: char| c == '`' || c == ' ';
            let space = if text.starts_with(edge) || text.ends_with(edge) {
                " "
            } else {
                ""
            };
            format!("{fence}{space}{text}{space}{fence}")
        }
        Markup::Rst => {
            // Two backticks end it, before a space or punctuation. Nothing
            // can be escaped in it, so what it cannot hold is plain text.
            let ends = text.match_indices("``").any(|(at, _)| {
                let after = text[at..].trim_start_matches('`').chars().next();
                after.is_none_or(|c| !c.is_alphanumeric())
            });
            let space = |c: char| c.is_whitespace();
            if text.is_empty()
                || ends
                || text.ends_with('`')
                || text.starts_with(space)
                || text.ends_with(space)
            {
                escape(text, RST_SPECIAL)
            } else {
                format!("``{text}``")
            }
        }
    }
}

/// `text` as it is, whatever is in it.
fn plain(markup: Markup, text: &str) -> String {
    match markup {
        Markup::Md => escape(text, MD_SPECIAL),
        Markup::Rst => escape(text, RST_SPECIAL),
    }
}

/// What Markdown may read as markup.
const MD_SPECIAL: &str = "\\`*_[]<>&$~{}#";

/// What reStructuredText may read as markup.
const RST_SPECIAL: &str = "\\`*_|<>";

/// `text` with a backslash before each character of `special`.
fn escape(text: &str, special: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if special.contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The directive that places `item`.
fn auto(markup: Markup, item: &Value, options: &Kwargs) -> Result<String, Error> {
    let Some(value) = item.downcast_object_ref::<ItemValue>() else {
        return Err(wrong(format!("`auto` takes an item, not {}", item.kind())));
    };
    let Some(data) = value.model.items.get(value.at) else {
        return Err(wrong("`auto`: no such item"));
    };
    if data.directive.is_none() && data.is_reexport {
        return Err(wrong(format!(
            "`auto`: `{}` is a re-export of what is not among the extracted items",
            data.qualified
        )));
    }
    let Some(directive) = &data.directive else {
        return Err(wrong(format!(
            "`auto`: `{}` is {} {}, which has no auto directive; place its `members`",
            data.qualified,
            article(&data.construct),
            data.construct
        )));
    };
    let mut lines = Vec::new();
    match options.get::<Option<bool>>("members")? {
        Some(true) => lines.push(":with-members:".to_owned()),
        Some(false) => lines.push(":no-members:".to_owned()),
        None => {}
    }
    match options.get::<Option<bool>>("summary")? {
        Some(true) => lines.push(":with-summary:".to_owned()),
        Some(false) => lines.push(":no-summary:".to_owned()),
        None => {}
    }
    if let Some(preset) = options.get::<Option<String>>("preset")? {
        style_named(&preset)
            .map_err(|unknown| wrong(format!("`auto`: unknown `preset` {unknown}")))?;
        lines.push(format!(":dialect-preset: {preset}"));
    }
    options.assert_all_used()?;
    Ok(match markup {
        Markup::Md => {
            lines.insert(0, format!("```{{{directive}}} {}", data.placed));
            lines.push("```".to_owned());
            lines.join("\n")
        }
        Markup::Rst => {
            lines.insert(0, format!(".. {directive}:: {}", data.placed));
            lines.join("\n   ")
        }
    })
}

/// A link from the page at `from` to `page`.
fn link(markup: Markup, from: &str, page: &Value) -> Result<String, Error> {
    let Some(value) = page.downcast_object_ref::<PageValue>() else {
        return Err(wrong(format!("`link` takes a page, not {}", page.kind())));
    };
    let Some(data) = value.model.pages.get(value.at) else {
        return Err(wrong("`link`: no such page"));
    };
    let url = relative(from, &data.source);
    Ok(match markup {
        Markup::Md => {
            let url = if url.contains([' ', '(', ')']) {
                format!("<{url}>")
            } else {
                url
            };
            format!("[{}]({url})", plain(markup, &data.title))
        }
        // One with an `@` would be an e-mail address.
        Markup::Rst => format!(
            "`{} <{}>`__",
            plain(markup, &data.title),
            url.replace('@', "%40")
        ),
    })
}

/// The path of the source `to`, from the page `from`.
fn relative(from: &str, to: &str) -> String {
    let from: Vec<&str> = from.split('/').collect();
    let to: Vec<&str> = to.split('/').collect();
    let dirs = from.len().saturating_sub(1);
    let same = from[..dirs]
        .iter()
        .zip(&to[..to.len().saturating_sub(1)])
        .take_while(|(a, b)| a == b)
        .count();
    let mut out = "../".repeat(dirs - same);
    out.push_str(&to[same..].join("/"));
    out
}
