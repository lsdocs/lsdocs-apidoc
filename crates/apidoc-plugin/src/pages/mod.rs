//! The pages generated for a project's API: the hook `pages`.

pub(crate) mod layout;
pub(crate) mod model;
pub(crate) mod settings;
pub(crate) mod templates;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use lsdocs_plugin_sdk::hooks::{ProjectOutput, RunProject};
use lsdocs_plugin_sdk::protocol::{HostParseParams, ParseResult};
use lsdocs_plugin_sdk::{Context, PluginError, PluginResult};
use serde_json::Value;
use tokio::task::JoinSet;

use crate::extraction::Extractor;
use crate::pages::layout::{Page, lay_out};
use crate::pages::model::Model;
use crate::pages::settings::{Markup, PageSettings};
use crate::pages::templates::{Project, Templates};
use crate::{Family, domain, extract_error, prepare, read_options};

/// How many pages are parsed at a time.
const AT_ONCE: usize = 16;

/// The `pages` hook.
pub(crate) struct Pages<F> {
    pub family: Arc<F>,
    pub extractor: Arc<Extractor<F>>,
}

/// What the author wrote at a page's path.
pub(crate) struct Written {
    /// The files that would take its place.
    pub looked_for: Vec<String>,
    /// The source path of the one there.
    pub source: Option<String>,
}

/// The file in the source directory `dir` that takes the place of `page`.
pub(crate) fn written(dir: Option<&Path>, page: &Page<'_>) -> Written {
    let mut out = Written {
        looked_for: Vec::new(),
        source: None,
    };
    let Some(dir) = dir else {
        return out;
    };
    for markup in [Markup::Md, Markup::Rst] {
        let source = format!("{}.{}", page.stem, markup.extension());
        let file = dir.join(&source);
        if out.source.is_none() && file.is_file() {
            out.source = Some(source);
        }
        out.looked_for.push(file.to_string_lossy().into_owned());
    }
    out
}

/// A page to parse.
struct Rendered {
    source: String,
    /// The path of its template, for messages.
    template: String,
    markup: Markup,
    text: String,
}

impl<F: Family> RunProject for Pages<F> {
    async fn run(&self, out: &mut ProjectOutput, ctx: &Context) -> PluginResult<()> {
        let family = &*self.family;
        let (options, _) = read_options(family, ctx.settings())?;
        let settings = PageSettings::read(family, &options.pages).map_err(PluginError::new)?;
        if settings.root.is_none() {
            return Ok(());
        }
        let extracted = self
            .extractor
            .refresh(ctx)
            .await
            .map_err(|e| extract_error(family, &e))?;
        for (file, _) in &extracted.files {
            out.depends_on(file.clone());
        }
        // `generate` reports the problems with the items.
        let prepared = prepare::items(family, &options, &extracted.items, ctx)?;
        let (pages, diagnostics) = lay_out(family, &settings, &prepared);
        for diagnostic in diagnostics {
            out.diagnostic(diagnostic);
        }
        let info = ctx.project();
        let root = info.root.clone().map(PathBuf::from).unwrap_or_default();
        let templates = Templates::load(&settings, &root).map_err(PluginError::new)?;
        for file in templates.files(family, &pages) {
            out.depends_on(file);
        }
        let source_dir = info.source_dir.as_deref().map(Path::new);
        let mut sources = Vec::new();
        let mut chosen = Vec::new();
        for page in &pages {
            let written = written(source_dir, page);
            for file in written.looked_for {
                out.depends_on(file);
            }
            let template = templates.choose(family, page);
            match written.source {
                Some(source) => {
                    sources.push(source);
                    chosen.push(None);
                }
                None => {
                    sources.push(format!("{}.{}", page.stem, template.markup.extension()));
                    chosen.push(Some(template));
                }
            }
        }
        let model = Arc::new(Model::new(family, &pages, &sources, &prepared));
        let project = Project {
            name: info.name.clone(),
            version: info.version.clone(),
        };
        let mut rendered = Vec::new();
        for (at, template) in chosen.iter().enumerate() {
            let Some(template) = template else {
                continue;
            };
            let mut text = templates
                .render(template, &model, at, &project)
                .map_err(|e| PluginError::new(format!("{e} (in `{}`)", sources[at])))?;
            // Jinja takes the last one off.
            if !text.ends_with('\n') {
                text.push('\n');
            }
            rendered.push(Rendered {
                source: sources[at].clone(),
                template: templates.path(template),
                markup: template.markup,
                text,
            });
        }
        parse(rendered, &settings, out, ctx).await
    }
}

/// Parses `pages` with the project's parsers and adds them to `out`, in
/// order.
async fn parse(
    pages: Vec<Rendered>,
    settings: &PageSettings,
    out: &mut ProjectOutput,
    ctx: &Context,
) -> PluginResult<()> {
    let mut about = Vec::new();
    let mut waiting = Vec::new();
    for (at, page) in pages.into_iter().enumerate() {
        waiting.push((
            at,
            HostParseParams {
                extension: page.markup.extension().to_owned(),
                source: page.source.clone(),
                text: page.text,
                ..HostParseParams::default()
            },
        ));
        about.push((page.source, page.template, page.markup));
    }
    let mut waiting = waiting.into_iter();
    let mut running: JoinSet<(usize, PluginResult<ParseResult>)> = JoinSet::new();
    let mut parsed: Vec<Option<ParseResult>> = about.iter().map(|_| None).collect();
    loop {
        while running.len() < AT_ONCE
            && let Some((at, params)) = waiting.next()
        {
            let ctx = ctx.clone();
            running.spawn(async move { (at, ctx.host_parse(params).await) });
        }
        let Some(done) = running.join_next().await else {
            break;
        };
        let (at, result) =
            done.map_err(|e| PluginError::new(format!("a page could not be parsed: {e}")))?;
        let result = result.map_err(|e| {
            let (source, template, markup) = &about[at];
            let extension = markup.extension();
            let set = settings.markup.extension();
            PluginError::new(format!(
                "`pages`: `markup` is `{set}`, and `{source}` is made from `{template}`, \
                 but its `.{extension}` cannot be parsed: {e}"
            ))
        })?;
        parsed[at] = Some(result);
    }
    for (result, (source, template, _)) in parsed.into_iter().zip(about) {
        let Some(result) = result else {
            continue;
        };
        for mut diagnostic in result.diagnostics {
            // Which line of the template a line of the page is from is not
            // known.
            diagnostic.span = None;
            diagnostic.source = Some(template.clone());
            diagnostic.message = format!("{} (in `{source}`)", diagnostic.message);
            out.diagnostic(diagnostic);
        }
        for file in result.dependencies {
            out.depends_on(file);
        }
        let mut document = result.document;
        // No file has the text its nodes are in.
        domain::set_spans(&mut document.children, None);
        document
            .metadata
            .insert("generated".to_owned(), Value::Bool(true));
        out.document(document);
    }
    Ok(())
}
