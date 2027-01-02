//! Items to document nodes, for the items auto directives place in
//! hand-written pages.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use lsdocs_apidoc::docstring::{self, Docs, Entry, Locator};
use lsdocs_apidoc::index::Entry as Indexed;
use lsdocs_apidoc::{DocNode, DocStyle, Index, Item, RecordedNode, SignatureLink};
use lsdocs_plugin_sdk::doctree::{
    Admonition, CodeBlock, Custom, DefinitionDescription, DefinitionList, DefinitionTerm, Document,
    Emphasis, InlineCode, Link, LinkTarget, Node, Paragraph, PendingReference, Role, Span, Strong,
    plain_text, text,
};
use lsdocs_plugin_sdk::fragment::{move_spans, pin_spans, spans_to_origin};
use lsdocs_plugin_sdk::protocol::{
    Diagnostic, Fragment, FragmentContext, HostParseParams, Origin, OriginSpan, Severity,
};
use lsdocs_plugin_sdk::{Context, relative_path};
use serde_json::json;

use crate::defaults::AutoDefaults;
use crate::images::Images;
use crate::parts::{body, field};
use crate::syntax::{Entries, FileSyntax, FileSyntaxes, file_key};
use crate::{Language, Options, State, domain, names, parts, showing, warning};

/// What an item's block has besides its own documentation.
pub(crate) struct Block {
    /// Whether its members' blocks are in it.
    pub members: bool,
    /// Whether a group placed it.
    pub grouped: bool,
    /// What comes before the members.
    pub summary: Vec<Node>,
    /// The path of the item it is shown in, if any.
    pub within: Option<Vec<String>>,
}

/// Renders items, parsing doc comments through the host.
pub(crate) struct Renderer<'a, L: Language> {
    pub language: &'a L,
    /// The language's vocabulary, built once.
    vocabulary: Arc<crate::Vocabulary>,
    /// Whether unprefixed roles are this domain's (`primary`).
    bare: bool,
    /// The doc comment syntax of each file the domain's items are in, by
    /// [`crate::syntax::file_key`].
    files: Option<&'a BTreeMap<String, FileSyntax>>,
    /// What the domain's auto directives do unless told otherwise.
    pub defaults: AutoDefaults,
    /// The syntax of a doc comment whose file is unknown or not in `files`:
    /// the plugin-wide settings, else the language's defaults.
    fallback: FileSyntax,
    /// The dialect preset the doc comments are read with, whatever their
    /// files' syntax is.
    preset: Option<DocStyle>,
    images: Images,
    ctx: &'a Context,
    diagnostics: Arc<Mutex<Vec<Diagnostic>>>,
    /// The page items are placed on, without its content: its `sources`
    /// get the files of the doc comments shown.
    page: Arc<Mutex<Document>>,
}

/// Parsed doc comment pieces, by their syntax, text and where they come
/// from (the same text in two places is parsed for each, so findings point
/// at both).
pub(crate) type Parsed = BTreeMap<PieceKey, Vec<Node>>;

/// A piece's format, dialect preset, text and origin (file and spans, each
/// as `[text start, text end, source start, source end]`).
pub(crate) type PieceKey = (
    String,
    Option<String>,
    String,
    Option<(String, Vec<[u32; 4]>)>,
);

fn key(syntax: &FileSyntax, text: &str, origin: Option<&Origin>) -> PieceKey {
    (
        syntax.format.clone(),
        syntax.style.dialect_preset().map(str::to_owned),
        text.to_owned(),
        origin.map(|o| {
            let spans = o
                .spans
                .iter()
                .map(|s| [s.text.start, s.text.end, s.source.start, s.source.end])
                .collect();
            (o.source.clone(), spans)
        }),
    )
}

impl<'a, L: Language> Renderer<'a, L> {
    /// Whether unprefixed roles are this domain's (`primary`); they are
    /// unless set otherwise.
    pub fn bare(mut self, bare: bool) -> Self {
        self.bare = bare;
        self
    }

    /// A renderer for `language`'s items, their doc comments in the syntax
    /// `files` gives their files.
    pub fn new(
        language: &'a L,
        options: &Options,
        files: &'a FileSyntaxes,
        ctx: &'a Context,
    ) -> Self {
        Self {
            files: files.get(language.domain()),
            fallback: Entries::default().syntax_of(language, options, None),
            defaults: AutoDefaults::of(options, language.domain()),
            vocabulary: Arc::new(language.vocabulary()),
            preset: None,
            bare: true,
            images: Images::new(options, ctx),
            language,
            ctx,
            diagnostics: Arc::default(),
            page: Arc::default(),
        }
    }

    /// This renderer, placing items on `page`.
    pub fn on_page(mut self, page: &Document) -> Self {
        let mut own = Document::new(page.source.as_str());
        own.sources.clone_from(&page.sources);
        self.page = Arc::new(Mutex::new(own));
        self
    }

    /// The files the page's content comes from, those of the doc comments
    /// shown so far added.
    pub fn sources(&self) -> Vec<String> {
        let page = self.page.lock().unwrap_or_else(PoisonError::into_inner);
        page.sources.clone()
    }

    /// `nodes`, a parsed piece of `item`'s doc comment, for the page: their
    /// spans name the file.
    pub fn for_page(&self, item: &Item, mut nodes: Vec<Node>) -> Vec<Node> {
        // Without a file, they have none.
        if let Some(file) = self.file(item) {
            let mut page = self.page.lock().unwrap_or_else(PoisonError::into_inner);
            move_spans(&mut nodes, &Document::new(file), &mut page);
        }
        nodes
    }

    /// This renderer, copying the images of the doc comments it parses.
    pub fn copying_images(mut self) -> Self {
        self.images = self.images.copying();
        self
    }

    /// The images of the doc comments parsed.
    pub fn images(&self) -> &Images {
        &self.images
    }

    /// This renderer, reading doc comments with `preset` if there is one.
    /// The problems it finds are this one's.
    pub fn with_preset(&self, preset: Option<DocStyle>) -> Self {
        Self {
            language: self.language,
            vocabulary: Arc::clone(&self.vocabulary),
            bare: self.bare,
            files: self.files,
            defaults: self.defaults,
            fallback: self.fallback.clone(),
            preset,
            images: self.images.clone(),
            ctx: self.ctx,
            diagnostics: Arc::clone(&self.diagnostics),
            page: Arc::clone(&self.page),
        }
    }

    /// This renderer, the problems it finds left aside.
    pub fn quiet(&self) -> Self {
        Self {
            diagnostics: Arc::default(),
            ..self.with_preset(self.preset)
        }
    }

    /// The language's vocabulary.
    pub fn vocabulary(&self) -> &crate::Vocabulary {
        &self.vocabulary
    }

    fn warn(&self, message: String) {
        self.push(warning(None, message));
    }

    /// A diagnostic already pushed (a doc comment shown again) is not
    /// pushed twice.
    fn push(&self, diagnostic: Diagnostic) {
        let mut diagnostics = self
            .diagnostics
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if !diagnostics.contains(&diagnostic) {
            diagnostics.push(diagnostic);
        }
    }

    /// The keys of the pieces of `item`'s own doc comment, in document
    /// order.
    pub fn piece_keys(&self, item: &Item) -> Vec<PieceKey> {
        let Some(docs) = self.docs(item) else {
            return Vec::new();
        };
        let syntax = self.syntax_of(item);
        let written = self.text(item).unwrap_or_default().0;
        let locator = Locator::new(&written, &item.docs_map);
        pieces(&docs)
            .into_iter()
            .map(|text| {
                key(
                    &syntax,
                    &text,
                    self.origin(item, &locator, &docs, &text).as_ref(),
                )
            })
            .collect()
    }

    /// Takes the problems found so far.
    pub fn take_diagnostics(&self) -> Vec<Diagnostic> {
        std::mem::take(
            &mut self
                .diagnostics
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        )
    }

    /// The syntax `item`'s doc comment is read in: its file's, or the
    /// preset's.
    pub fn syntax_of(&self, item: &Item) -> Cow<'_, FileSyntax> {
        let of_file = self.syntax_of_docs(item);
        match self.preset {
            Some(preset) => Cow::Owned(of_file.with_preset(preset)),
            None => Cow::Borrowed(of_file),
        }
    }

    /// The syntax the settings give the file of `item`'s doc comment, or
    /// else, if no entry holds that, `item`'s own.
    fn syntax_of_docs(&self, item: &Item) -> &FileSyntax {
        let of_docs = item.docs_file.as_deref();
        of_docs
            .and_then(|file| self.known_syntax(file))
            .unwrap_or_else(|| self.own_syntax(item))
    }

    /// The syntax the settings give `item`'s file.
    fn own_syntax(&self, item: &Item) -> &FileSyntax {
        let own = item.location.as_ref();
        own.and_then(|l| self.known_syntax(&l.file))
            .unwrap_or(&self.fallback)
    }

    fn known_syntax(&self, file: &str) -> Option<&FileSyntax> {
        let key = file_key(self.ctx.project().root.as_deref(), file);
        self.files?.get(&key)
    }

    /// The groups `item`'s doc comments (its overloads' included) tag it
    /// with and those the source puts it in, each once.
    pub fn groups(&self, item: &Item) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for one in item.declarations() {
            // Those are in its own file, whatever the one shown is from.
            let own = self.own_syntax(one);
            let merged = one.merged_docs.iter();
            let merged = merged.flat_map(|docs| self.without_tags(own, docs).1);
            let tagged = self.text(one).unwrap_or_default().1.into_iter();
            let tagged = tagged.chain(merged);
            for group in one.groups.iter().cloned().chain(tagged) {
                if !out.contains(&group) {
                    out.push(group);
                }
            }
        }
        out
    }

    /// `item`'s doc comment without its group tags, and their groups.
    pub fn text(&self, item: &Item) -> Option<(String, Vec<String>)> {
        Some(self.without_tags(self.syntax_of_docs(item), item.docs.as_deref()?))
    }

    /// `docs`, a doc comment read as `of_file`, without its group tags, and their
    /// groups: those the settings read. What a preset reads as a tag too
    /// is not shown, but names no group.
    fn without_tags(&self, of_file: &FileSyntax, docs: &str) -> (String, Vec<String>) {
        let take = |docs: &str, syntax: &FileSyntax| {
            docstring::take_groups(docs, syntax.style, has_fences(syntax))
        };
        let (docs, groups) = take(docs, of_file);
        match self.preset {
            Some(preset) => (take(&docs, &of_file.with_preset(preset)).0, groups),
            None => (docs, groups),
        }
    }

    /// What `item`'s doc comment and its extractor say; `None` for
    /// nothing.
    pub fn docs(&self, item: &Item) -> Option<Docs> {
        let written = self
            .text(item)
            .filter(|(d, _)| !d.trim().is_empty())
            .map(|(d, _)| {
                // A tag's line is empty for the parser, not spaces the
                // author could be told to remove.
                let lines: Vec<&str> = d
                    .split('\n')
                    .zip(item.docs.as_deref().unwrap_or_default().split('\n'))
                    .map(|(line, was)| {
                        if line.trim().is_empty() && !was.trim().is_empty() {
                            ""
                        } else {
                            line
                        }
                    })
                    .collect();
                let syntax = self.syntax_of(item);
                docstring::parse_in(&lines.join("\n"), syntax.style, has_fences(&syntax))
            });
        if written.is_none() && item.deprecated.is_none() && item.sections.is_empty() {
            return None;
        }
        let mut docs = written.unwrap_or_default();
        if docs.deprecated.is_none() {
            docs.deprecated.clone_from(&item.deprecated);
        }
        docs.sections.extend(item.sections.iter().cloned());
        Some(docs)
    }

    /// Where `piece`, a part of `docs` (what `item`'s doc comment says),
    /// comes from: its file and the spans `locator`, of the comment
    /// without its group tags, finds. `None` if unknown.
    pub fn origin(
        &self,
        item: &Item,
        locator: &Locator<'_>,
        docs: &Docs,
        piece: &str,
    ) -> Option<Origin> {
        let source = self.file(item)?;
        // Sections may stand between the body's parts.
        let whole = [piece.to_owned()];
        let parts = if docs.body_parts.is_empty() || piece != docs.body {
            &whole[..]
        } else {
            &docs.body_parts
        };
        let mut spans = Vec::new();
        let mut at = 0;
        for part in parts {
            spans.extend(locator.locate(part).into_iter().map(|s| OriginSpan {
                text: Span::new(s.text[0] + at, s.text[1] + at),
                source: Span::new(s.source[0], s.source[1]),
            }));
            // A blank line joins the parts.
            at += u32::try_from(part.len() + 2).ok()?;
        }
        (!spans.is_empty()).then_some(Origin {
            source,
            offset: 0,
            spans,
        })
    }

    /// The path of the file `item`'s doc comment is in, as an origin names it.
    pub fn file(&self, item: &Item) -> Option<String> {
        Some(origin_path(
            self.ctx.project().root.as_deref(),
            item.file_of_docs()?,
        ))
    }

    /// Parses the doc comment pieces of `items` and their overloads, as
    /// part of `page`. The spans of their nodes are in the items' files,
    /// where known. Pieces already in `known` are not parsed again.
    pub async fn parse_docs(&self, items: &[&Item], page: &str, known: &Parsed) -> Parsed {
        let mut pieces_of = Vec::new();
        for item in items.iter().flat_map(|item| item.declarations()) {
            if let Some(docs) = self.docs(item) {
                // The text without its tags keeps its offsets.
                let written = self.text(item).unwrap_or_default().0;
                let locator = Locator::new(&written, &item.docs_map);
                for text in pieces(&docs) {
                    let origin = self.origin(item, &locator, &docs, &text);
                    pieces_of.push((self.syntax_of(item), text, origin));
                }
            }
        }
        self.parse_pieces(pieces_of, page, known).await
    }

    /// Parses `pieces` of doc comments, each with its syntax and origin,
    /// as [`Renderer::parse_docs`] does those of items.
    pub async fn parse_pieces(
        &self,
        pieces: Vec<(Cow<'_, FileSyntax>, String, Option<Origin>)>,
        page: &str,
        known: &Parsed,
    ) -> Parsed {
        let mut parsed = Parsed::new();
        for (syntax, text, origin) in pieces {
            let key = key(&syntax, &text, origin.as_ref());
            if text.trim().is_empty() || parsed.contains_key(&key) || known.contains_key(&key) {
                continue;
            }
            let from = origin.clone();
            // A problem without a place may then be in copied text, which
            // is not of the file.
            let copies = from.as_ref().is_some_and(|o| has_copies(&text, o));
            let params = HostParseParams {
                extension: syntax.format.clone(),
                source: page.to_owned(),
                text: text.clone(),
                fragment: Some(Fragment {
                    context: FragmentContext::Block,
                    dialect_preset: syntax.style.dialect_preset().map(str::to_owned),
                }),
                origin,
                ..HostParseParams::default()
            };
            let nodes = match self.ctx.host_parse(params).await {
                Ok(result) => {
                    for d in result.diagnostics {
                        let is_config = d.code.as_deref() == Some("config");
                        if from.is_some() && (d.span.is_some() || !copies || is_config) {
                            // Spans and source point into the doc comment.
                            self.push(located(d));
                        } else if !d.lint {
                            // Spans, if any, are the piece's own: report
                            // without. Copied text is linted where it is
                            // written.
                            self.warn(format!("in a doc comment: {}", d.message));
                        }
                    }
                    let mut nodes = result.document.children;
                    self.code_blocks(&mut nodes);
                    match &from {
                        Some(origin) => spans_to_origin(&mut nodes, &text, origin),
                        None => pin_spans(&mut nodes, None),
                    }
                    let mut problem = |node: &Node, message: String| match &from {
                        Some(origin) if node.span().is_some() || !copies => {
                            self.push(Diagnostic {
                                source: Some(origin.source.clone()),
                                code: Some("broken-link".to_owned()),
                                ..warning(node.span(), message)
                            });
                        }
                        _ => self.warn(format!("in a doc comment: {message}")),
                    };
                    let domain = self.language.domain();
                    self.images
                        .place(&mut nodes, domain, page, self.ctx, &mut problem);
                    nodes
                }
                Err(e) => {
                    self.warn(format!("cannot parse a doc comment: {e}"));
                    vec![Node::Paragraph(Paragraph {
                        span: None,
                        children: vec![text_node(&text)],
                    })]
                }
            };
            parsed.insert(key, nodes);
        }
        parsed
    }

    /// Lets the language adjust the code blocks in `nodes`, those written
    /// as directives included.
    fn code_blocks(&self, nodes: &mut [Node]) {
        for node in nodes {
            if let Node::CodeBlock(block) = node {
                self.language.code_block(block);
            } else if let Node::Directive(directive) = node
                && CODE_DIRECTIVES.contains(&directive.name.as_str())
            {
                let mut block = CodeBlock {
                    span: directive.span,
                    language: directive.argument.take(),
                    value: directive.content.take().unwrap_or_default(),
                    ..CodeBlock::default()
                };
                self.language.code_block(&mut block);
                directive.argument = block.language;
                directive.content = Some(block.value).filter(|v| !v.is_empty());
            } else if let Some(children) = node.children_mut() {
                self.code_blocks(children);
            }
        }
    }

    /// `item` for a hand-written page (`<domain>:auto`), with what `shown`
    /// says: a block with its signatures, each followed by its
    /// documentation, and below the last also the summary and the members'
    /// blocks (no heading). It has an anchor where links go to it.
    /// The doc comments come parsed, as `generate` parsed them for `page`.
    pub fn auto(
        &self,
        item: &Item,
        shown: Block,
        page: &str,
        state: &State,
        parsed: &Parsed,
    ) -> Node {
        let Block {
            members,
            grouped,
            summary,
            within,
        } = shown;
        let domain = self.language.domain();
        let key = state.anchors.0.key(domain, item);
        let owner = state.owners.0.0.get(&key);
        let anchor = key.1;
        let target = owner.is_some_and(|owner| owner.page == page && owner.grouped == grouped)
            && !names::is_aside(&item.path);
        let written = showing::Written {
            anchor: anchor.clone(),
            file: self.file(item),
            elsewhere: owner.is_some_and(|owner| owner.page != page),
            preset: self.preset,
        };
        let mut children = Vec::new();
        if target {
            children.push(crate::object_target(
                self.language,
                &self
                    .vocabulary
                    .object_type(domain, &item.kind, item.construct.as_deref()),
                &item.path,
                anchor.clone(),
                None,
            ));
        }
        // What is below the last signature.
        let mut below = Vec::new();
        for (signatures, documented) in self.layout(item) {
            children.extend(body(std::mem::take(&mut below)));
            children.push(self.signature(&signatures, page, state));
            let Some(one) = documented else {
                continue;
            };
            if item.overloads.is_empty() {
                below = self.documentation(one, page, parsed, &state.index.0, &written);
                continue;
            }
            let written = showing::Written {
                file: self.file(one),
                ..written.clone()
            };
            let nodes = self.documentation(one, page, parsed, &state.index.0, &written);
            below.push(showing::overload(nodes, &written));
        }
        below.extend(self.reexport(item, page, state));
        below.extend(summary);
        if members {
            for member in state.listing(self.preset).listed(item, domain) {
                let shown = Block {
                    members,
                    grouped,
                    summary: Vec::new(),
                    within: Some(item.path.clone()),
                };
                below.push(self.auto(member, shown, page, state, parsed));
            }
        }
        children.extend(body(below));
        let mut block = api_item(self.language, item, children);
        if target {
            parts::list(&mut block, &self.title(item, within.as_deref(), state));
        }
        showing::mark(&mut block, target.then_some(&anchor), grouped, &written);
        block
    }

    /// What `item` is called in the table of contents, shown in the one at
    /// `within`: if that has it by a re-export, the name it has there.
    fn title(&self, item: &Item, within: Option<&[String]>, state: &State) -> String {
        let is_there = |path: &[String]| path.split_last().map(|(_, parent)| parent) == within;
        let names = match within {
            Some(_) if !is_there(&item.path) => {
                state.names.0.of(self.language.domain(), &item.path)
            }
            _ => Vec::new(),
        };
        let path = names.iter().find(|name| is_there(name));
        names::title(
            path.unwrap_or(&item.path),
            within,
            self.language.separator(),
        )
    }

    /// A link to what a re-export that stands on its own is a name of, if
    /// that is here.
    fn reexport(&self, item: &Item, page: &str, state: &State) -> Option<Node> {
        let domain = self.language.domain();
        let of = item
            .reexport_of
            .as_ref()
            .filter(|_| self.language.reexports_are_names())?;
        let of = state.names.0.stands_for(domain, &item.path).unwrap_or(of);
        let entry = state.index.0.at(domain, of).next()?;
        let name = Node::InlineCode(InlineCode {
            span: None,
            value: of.join(self.language.separator()),
        });
        let name = link(page, &entry.page, Some(&entry.anchor), vec![name]);
        Some(Node::Paragraph(Paragraph {
            span: None,
            children: vec![text("Re-export of "), name, text(".")],
        }))
    }

    /// What is shown for `item`: signatures, each time with what the
    /// comment below them is of. An overload without a comment is shown
    /// with the one before it, or the first that has one.
    fn layout<'i>(&self, item: &'i Item) -> Vec<(Vec<&'i Item>, Option<&'i Item>)> {
        if item.overloads.is_empty() {
            return vec![(vec![item], Some(item))];
        }
        let all = || item.overloads.iter().collect::<Vec<_>>();
        // Whether it says something, and that is not only of itself.
        let said: Vec<(bool, bool)> = item
            .overloads
            .iter()
            .map(|one| {
                let docs = self.docs(one);
                let shared = docs.as_ref().is_some_and(|d| d.deprecated.is_none());
                (docs.is_some(), shared)
            })
            .collect();
        if self.docs(item).is_some() {
            let documented = item.overloads.iter().zip(&said).filter(|(_, said)| said.0);
            let mut out = vec![(all(), Some(item))];
            out.extend(documented.map(|(one, _)| (vec![one], Some(one))));
            return out;
        }
        let mut documented = item.overloads.iter().zip(&said).filter(|(_, said)| said.0);
        match (documented.next(), documented.next()) {
            (None, _) => return vec![(all(), None)],
            (Some((one, (_, true))), None) => return vec![(all(), Some(one))],
            _ => {}
        }
        let mut out: Vec<(Vec<&Item>, Option<&Item>)> = Vec::new();
        // Whether one without a comment may join the last ones.
        let mut open = false;
        for (one, &(says, shared)) in item.overloads.iter().zip(&said) {
            match out.last_mut() {
                Some((signatures, _)) if open && !says => signatures.push(one),
                Some((signatures, documented)) if documented.is_none() && shared => {
                    signatures.push(one);
                    *documented = Some(one);
                    open = true;
                }
                _ => {
                    out.push((vec![one], says.then_some(one)));
                    open = !says || shared;
                }
            }
        }
        out
    }

    /// The signatures of `items`, below each other, with links to what
    /// their names stand for.
    fn signature(&self, items: &[&Item], page: &str, state: &State) -> Node {
        let mut value = String::new();
        let mut children = Vec::new();
        let mut names = Vec::new();
        // Where the text after the last link starts.
        let mut rest = 0;
        for item in items {
            if !value.is_empty() {
                value.push('\n');
            }
            let start = value.len();
            value.push_str(&self.language.signature(item));
            names.extend(parts::names_at(self.language, item, start, &value));
            for one in self.language.signature_links(item) {
                let [from, to] = one.at.map(|at| start + at as usize);
                let (Some(before), Some(name)) = (value.get(rest..from), value.get(from..to))
                else {
                    continue;
                };
                let link = match name.is_empty() {
                    true => None,
                    false => self.signature_link(item, &one, name, page, state),
                };
                if let Some(link) = link {
                    if !before.is_empty() {
                        children.push(text(before));
                    }
                    children.push(link);
                    rest = to;
                }
            }
        }
        if !children.is_empty() && rest < value.len() {
            children.push(text(&value[rest..]));
        }
        let code = CodeBlock {
            language: Some(self.language.code_language().to_owned()),
            value,
            children,
            ..CodeBlock::default()
        };
        parts::signature(code, names)
    }

    /// `name`, which stands for `to` in the signature of `item`: a link if
    /// that is documented here, or else a reference for other plugins.
    /// `None` if it is `item` itself.
    fn signature_link(
        &self,
        item: &Item,
        to: &SignatureLink,
        name: &str,
        page: &str,
        state: &State,
    ) -> Option<Node> {
        let domain = self.language.domain();
        let takes = |entry: &Indexed| {
            let role = self.vocabulary.role(&to.role);
            role.is_none_or(|r| r.takes.is_empty() || r.takes.contains(&entry.object_type))
        };
        let without: Vec<String> = to.target.iter().map(|p| template(p).to_owned()).collect();
        let domains = std::iter::once(domain).chain(self.vocabulary.fallback.iter().map(|d| &**d));
        let entry = domains
            .flat_map(|domain| [(domain, &to.target), (domain, &without)])
            .find_map(|(domain, path)| {
                let path = state.names.0.stands_for(domain, path).unwrap_or(path);
                state.index.0.at(domain, path).find(|e| takes(e))
            });
        // Another item may have the same path: a function and a type.
        if entry.is_some_and(|e| e.path == item.path && e.kind == item.kind) {
            return None;
        }
        let children = vec![text(name)];
        Some(match entry {
            Some(entry) => link(page, &entry.page, Some(&entry.anchor), children),
            None => Node::PendingReference(PendingReference {
                domain: domain.to_owned(),
                role: to.role.clone(),
                target: without.join(self.language.separator()),
                explicit: true,
                optional: true,
                children,
                ..PendingReference::default()
            }),
        })
    }

    /// What `text`, a piece of `item`'s doc comment from `origin`, is
    /// parsed as.
    pub fn key_of(&self, item: &Item, text: &str, origin: Option<&Origin>) -> PieceKey {
        key(&self.syntax_of(item), text, origin)
    }

    /// `nodes`, a parsed piece of `item`'s doc comment, with the nodes its
    /// extractor recorded in place.
    pub fn put(&self, item: &Item, nodes: Vec<Node>) -> Vec<Node> {
        if item.docs_nodes.is_empty() {
            return nodes;
        }
        let unnamed = |recorded: &RecordedNode| {
            matches!(recorded.node, DocNode::CodeBlock { language: None, .. })
        };
        let mut recorded = Cow::Borrowed(&item.docs_nodes);
        if recorded.iter().any(unnamed) {
            for recorded in recorded.to_mut().iter_mut().filter(|r| unnamed(r)) {
                let DocNode::CodeBlock { language, code } = &mut recorded.node else {
                    continue;
                };
                let mut block = CodeBlock {
                    value: std::mem::take(code),
                    ..CodeBlock::default()
                };
                self.language.code_block(&mut block);
                (*language, *code) = (block.language, block.value);
            }
        }
        let (nodes, diagnostics) = put_nodes(nodes, &recorded);
        for d in diagnostics {
            self.push(d);
        }
        nodes
    }

    /// Resolves the references in `nodes`, of `item`'s doc comment shown on
    /// `page`, against the plugin's index: this domain, then its fallbacks
    /// (every domain of the family is indexed before pages render).
    pub fn resolve(
        &self,
        nodes: &mut Vec<Node>,
        item: &Item,
        page: &str,
        index: &Index,
    ) -> Vec<Diagnostic> {
        let mut problems = Vec::new();
        domain::resolve_roles(
            self.language,
            &domain::Lookup::new(index, &self.vocabulary.fallback).bare(self.bare),
            nodes,
            page,
            &item.path,
            &mut problems,
        );
        problems
    }

    /// An item's documentation: its doc comment's parts, with references
    /// in them resolved from the item.
    pub fn documentation(
        &self,
        item: &Item,
        page: &str,
        parsed: &Parsed,
        index: &Index,
        place: &showing::Written,
    ) -> Vec<Node> {
        let Some(docs) = self.docs(item) else {
            return Vec::new();
        };
        let without_tags = self.text(item).unwrap_or_default().0;
        let locator = Locator::new(&without_tags, &item.docs_map);
        let get = |text: &str| {
            let origin = self.origin(item, &locator, &docs, text);
            let key = self.key_of(item, text, origin.as_ref());
            let nodes = parsed.get(&key).cloned().unwrap_or_default();
            self.put(item, self.for_page(item, nodes))
        };
        // Text the framework shows itself, with the references in it.
        let inlines = |text: &str| {
            let mut problems = Vec::new();
            let nodes = split_text(text, &item.docs_nodes, &mut problems);
            for d in problems {
                self.push(d);
            }
            nodes
        };
        let written = |text: &str| as_written(text, &item.docs_nodes);
        let shown = Shown {
            parsed: &get,
            inlines: &inlines,
            written: &written,
        };
        let mut out = Vec::new();
        if let Some(reason) = &docs.deprecated {
            out.push(Node::Admonition(Admonition {
                span: None,
                kind: "deprecated".into(),
                // The renderer's, so that a setting can change it.
                title: None,
                collapsible: None,
                children: get(reason),
            }));
        }
        out.extend(get(&docs.body));
        if let Some(value) = &docs.default {
            out.extend(shown.default(value));
        }
        if let Some(since) = &docs.since {
            out.push(Node::Paragraph(Paragraph {
                span: None,
                children: vec![Node::Emphasis(Emphasis {
                    span: None,
                    children: inlines(&format!("Added in version {since}.")),
                })],
            }));
        }
        let fields: [(&str, &str, &[Entry]); 7] = [
            ("parameters", "Parameters", &docs.params),
            ("type-parameters", "Type parameters", &docs.type_params),
            ("returns", "Returns", docs.returns.as_slice()),
            ("return-values", "Return values", &docs.return_values),
            ("yields", "Yields", docs.yields.as_slice()),
            ("raises", "Raises", &docs.raises),
            ("attributes", "Attributes", &docs.attributes),
        ];
        for (name, title, entries) in fields {
            out.extend(shown.entry_list(name, title, entries));
        }
        if !docs.examples.is_empty() {
            let mut examples = vec![field_title(if docs.examples.len() > 1 {
                "Examples"
            } else {
                "Example"
            })];
            for example in &docs.examples {
                if let Some(title) = &example.title {
                    examples.push(Node::Paragraph(Paragraph {
                        span: None,
                        children: vec![Node::Emphasis(Emphasis {
                            span: None,
                            children: inlines(title),
                        })],
                    }));
                }
                if example.code {
                    examples.push(Node::CodeBlock(CodeBlock {
                        language: Some(self.language.code_language().to_owned()),
                        value: written(&example.text),
                        ..CodeBlock::default()
                    }));
                } else {
                    examples.extend(get(&example.text));
                }
            }
            out.push(field("examples", examples));
        }
        // Sections of one title are one.
        let mut sections: Vec<(&String, Vec<Node>)> = Vec::new();
        for (title, body) in &docs.sections {
            let nodes = get(body);
            match sections.iter_mut().find(|(t, _)| *t == title) {
                Some((_, section)) => section.extend(nodes),
                None => sections.push((title, nodes)),
            }
        }
        for (title, children) in sections {
            let kind = title.to_lowercase();
            if matches!(
                kind.as_str(),
                "note"
                    | "notes"
                    | "warning"
                    | "warnings"
                    | "tip"
                    | "important"
                    | "caution"
                    | "danger"
                    | "attention"
                    | "hint"
                    | "error"
                    | "todo"
            ) {
                let singular = kind.trim_end_matches('s');
                out.push(Node::Admonition(Admonition {
                    span: None,
                    kind: singular.to_owned(),
                    // One that is only the kind's name is the renderer's.
                    title: (singular != kind).then(|| title.clone()),
                    collapsible: None,
                    children,
                }));
            } else {
                let mut section = vec![field_title(&written(title))];
                section.extend(children);
                out.push(field("section", section));
            }
        }
        if !docs.see_also.is_empty() {
            let mut see_also = vec![field_title("See also")];
            let mut places = locator.locate_related(&docs);
            if self.file(item).is_none() {
                places.fill(None);
            }
            // Names and URLs are at their places in the file, like the rest.
            let named = |node| self.for_page(item, vec![node]);
            see_also.extend(self.related(&docs.see_also, &get, &places, &named));
            out.push(field("see-also", see_also));
        }
        let problems = self.resolve(&mut out, item, page, index);
        for problem in problems.into_iter().filter_map(|p| place.locate(p)) {
            self.push(problem);
        }
        out
    }

    /// The "see also" of a doc comment: `items` in one paragraph, up to
    /// one that is more than a paragraph. `places` is where each name or URL
    /// is in the item's file, and `named` puts a node with such a span on
    /// the page.
    fn related(
        &self,
        items: &[String],
        parsed: &dyn Fn(&str) -> Vec<Node>,
        places: &[Option<[u32; 2]>],
        named: &dyn Fn(Node) -> Vec<Node>,
    ) -> Vec<Node> {
        let mut out = Vec::new();
        let mut children: Vec<Node> = Vec::new();
        let paragraph = |children| {
            Node::Paragraph(Paragraph {
                span: None,
                children,
            })
        };
        for (item, place) in items.iter().zip(places) {
            let span = place.map(|[start, end]| Span::new(start, end));
            let nodes = if docstring::is_name(item) {
                let name = docstring::without_parameters(item);
                named(Node::Role(Role {
                    span,
                    name: format!("{}:obj", self.language.domain()),
                    text: if name == item {
                        item.clone()
                    } else {
                        format!("{item} <{name}>")
                    },
                    children: vec![text(item)],
                }))
            } else if docstring::is_url(item) {
                named(Node::Link(Link {
                    span,
                    url: item.clone(),
                    children: vec![text(item)],
                    ..Link::default()
                }))
            } else {
                let mut nodes = parsed(item);
                match nodes.as_mut_slice() {
                    [Node::Paragraph(p)] => std::mem::take(&mut p.children),
                    _ => {
                        if !children.is_empty() {
                            out.push(paragraph(std::mem::take(&mut children)));
                        }
                        out.extend(nodes);
                        continue;
                    }
                }
            };
            if !children.is_empty() {
                children.push(text(", "));
            }
            children.extend(nodes);
        }
        if !children.is_empty() {
            out.push(paragraph(children));
        }
        out
    }
}

/// Whether the parser reads a "see also": it is no name or URL.
fn is_markup(related: &str) -> bool {
    !docstring::is_name(related) && !docstring::is_url(related)
}

/// The kind of a [`DocNode::Mention`], until `apply` resolves it: its
/// `domain`, `target` and `scope`, and the text as written.
pub(crate) const MENTION: &str = "api-mention";

/// The character a placeholder token starts with.
const TOKEN: char = '\u{E000}';

/// Whether the markup of a doc comment has fenced code blocks.
pub(crate) fn has_fences(syntax: &FileSyntax) -> bool {
    syntax.format != "rst"
}

/// The path of an item's file for an origin: `file` if absolute, or else
/// joined to the project `root`; with `/` separators.
pub(crate) fn origin_path(root: Option<&str>, file: &str) -> String {
    let path = match root {
        Some(root) if !file.starts_with('/') && !Path::new(file).is_absolute() => {
            format!("{}/{file}", root.trim_end_matches(['/', '\\']))
        }
        _ => file.to_owned(),
    };
    if cfg!(windows) {
        path.replace('\\', "/")
    } else {
        path
    }
}

/// `nodes`, a parsed piece of a doc comment, with each placeholder token
/// ([`lsdocs_apidoc::placeholder`]) in its text replaced by the node
/// `docs_nodes` records for it: a reference becomes the role node a
/// written role is (resolved later as one), and the others their doctree
/// nodes. A block alone in a paragraph replaces the paragraph; one inside
/// a sentence is shown as written, with a warning. So is one in verbatim
/// text (code, math, a link's title), without a warning. A token
/// whose index has no node stays as it is.
pub(crate) fn put_nodes(
    nodes: Vec<Node>,
    docs_nodes: &[RecordedNode],
) -> (Vec<Node>, Vec<Diagnostic>) {
    let mut diagnostics = Vec::new();
    let nodes = put(nodes, docs_nodes, &mut diagnostics);
    (nodes, diagnostics)
}

fn put(nodes: Vec<Node>, docs_nodes: &[RecordedNode], out: &mut Vec<Diagnostic>) -> Vec<Node> {
    let mut put_down = Vec::with_capacity(nodes.len());
    for mut node in nodes {
        if let Node::Paragraph(p) = &node
            && let Some(recorded) = lone_block(&p.children, docs_nodes)
        {
            put_down.push(block_node(recorded));
            continue;
        }
        if let Node::Text(t) = &node {
            put_down.extend(split_text(&t.value, docs_nodes, out));
            continue;
        }
        restore_verbatim(&mut node, docs_nodes);
        if let Some(children) = node.children_mut() {
            let taken = std::mem::take(children);
            *children = put(taken, docs_nodes, out);
        }
        put_down.push(node);
    }
    put_down
}

/// Puts what the doc comment had back at the tokens in `node`'s verbatim
/// text, which no parser reads.
fn restore_verbatim(node: &mut Node, docs_nodes: &[RecordedNode]) {
    let restore = |text: &mut String| {
        if text.contains(TOKEN) {
            *text = as_written(text, docs_nodes);
        }
    };
    // The parser has encoded a URL, tokens too.
    let restore_url = |url: &mut String| {
        if url.contains("%EE%80%80") {
            *url = url
                .replace("%EE%80%80", "\u{E000}")
                .replace("%EE%80%81", "\u{E001}");
        }
        restore(url);
    };
    match node {
        // The title of the heading it is for, as that is shown.
        Node::ObjectTarget(n) => {
            if let Some(title) = n.display.as_mut().filter(|t| t.contains(TOKEN)) {
                *title = plain_text(&split_text(title, docs_nodes, &mut Vec::new()));
            }
        }
        Node::Admonition(n) => {
            if let Some(title) = n.title.as_mut().filter(|t| t.contains(TOKEN)) {
                *title = plain_text(&split_text(title, docs_nodes, &mut Vec::new()));
            }
        }
        Node::CodeBlock(n) => restore(&mut n.value),
        Node::InlineCode(n) => restore(&mut n.value),
        Node::Raw(n) => restore(&mut n.value),
        Node::Math(n) => restore(&mut n.value),
        Node::Image(n) => {
            restore(&mut n.alt);
            restore_url(&mut n.url);
            n.title.iter_mut().for_each(restore);
        }
        Node::Link(n) => {
            restore_url(&mut n.url);
            n.title.iter_mut().for_each(restore);
        }
        Node::Directive(n) => {
            n.argument.iter_mut().for_each(restore);
            n.content.iter_mut().for_each(restore);
            for value in n.options.values_mut() {
                if let serde_json::Value::String(text) = value {
                    restore(text);
                }
            }
        }
        _ => {}
    }
}

/// `text` with each token replaced by what the doc comment had there.
fn as_written(text: &str, docs_nodes: &[RecordedNode]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(TOKEN) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let (shown, len) = match token_at(rest).and_then(|(i, len)| Some((docs_nodes.get(i)?, len)))
        {
            Some((recorded, len)) => (recorded.original.as_str(), len),
            None => {
                let len = TOKEN.len_utf8();
                (&rest[..len], len)
            }
        };
        out.push_str(shown);
        rest = &rest[len..];
    }
    out.push_str(rest);
    out
}

/// The index of the token at the start of `text`, and its length.
pub(crate) fn token_at(text: &str) -> Option<(usize, usize)> {
    let rest = text.strip_prefix(TOKEN)?;
    let digits = rest.find(|c: char| !c.is_ascii_digit())?;
    if digits == 0 || !rest[digits..].starts_with('\u{E001}') {
        return None;
    }
    let index = rest[..digits].parse().ok()?;
    Some((index, TOKEN.len_utf8() + digits + '\u{E001}'.len_utf8()))
}

/// The recorded block node a paragraph holding only its token stands for.
fn lone_block<'n>(children: &[Node], docs_nodes: &'n [RecordedNode]) -> Option<&'n RecordedNode> {
    let mut texts = children.iter().filter(|n| match n {
        Node::Text(t) => !t.value.trim().is_empty(),
        _ => true,
    });
    let (Some(Node::Text(t)), None) = (texts.next(), texts.next()) else {
        return None;
    };
    let value = t.value.trim();
    let (index, len) = token_at(value)?;
    let recorded = docs_nodes.get(index)?;
    (len == value.len() && recorded.node.is_block()).then_some(recorded)
}

/// `text` with its tokens replaced by their inline nodes.
fn split_text(text: &str, docs_nodes: &[RecordedNode], out: &mut Vec<Diagnostic>) -> Vec<Node> {
    let mut nodes = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(TOKEN) {
        plain.push_str(&rest[..at]);
        rest = &rest[at..];
        let found = token_at(rest).and_then(|(i, len)| docs_nodes.get(i).map(|r| (r, len)));
        let Some((recorded, len)) = found else {
            // Not a token of this doc comment: kept as written.
            let c = TOKEN.len_utf8();
            plain.push_str(&rest[..c]);
            rest = &rest[c..];
            continue;
        };
        rest = &rest[len..];
        if recorded.node.is_block() {
            out.push(warning(
                None,
                format!(
                    "in a doc comment: `{}` is a block inside a sentence; shown as written",
                    recorded.original
                ),
            ));
            plain.push_str(&recorded.original);
            continue;
        }
        if !plain.is_empty() {
            nodes.push(text_node(&std::mem::take(&mut plain)));
        }
        nodes.push(inline_node(recorded));
    }
    plain.push_str(rest);
    if !plain.is_empty() {
        nodes.push(text_node(&plain));
    }
    nodes
}

/// The doctree form of an inline doc node.
fn inline_node(recorded: &RecordedNode) -> Node {
    match &recorded.node {
        DocNode::Role {
            domain,
            role,
            target,
            title,
        } if domain == "std" => Node::PendingReference(PendingReference {
            domain: domain.clone(),
            role: role.clone(),
            target: target.clone(),
            explicit: title.is_some(),
            children: title.iter().map(|t| text_node(t)).collect(),
            ..PendingReference::default()
        }),
        DocNode::Mention {
            domain,
            target,
            scope,
        } => Node::Custom(Custom {
            span: None,
            kind: MENTION.to_owned(),
            attrs: [
                ("domain".to_owned(), json!(domain)),
                ("target".to_owned(), json!(target)),
                ("scope".to_owned(), json!(scope)),
            ]
            .into(),
            children: vec![text_node(&recorded.original)],
        }),
        DocNode::Role {
            domain,
            role,
            target,
            title,
        } => Node::Role(Role {
            name: format!("{domain}:{role}"),
            text: title
                .as_ref()
                .map_or_else(|| target.clone(), |t| format!("{t} <{target}>")),
            children: vec![text_node(title.as_deref().unwrap_or(target))],
            ..Role::default()
        }),
        DocNode::Link { url, title } => Node::Link(Link {
            url: url.clone(),
            children: vec![text_node(title.as_deref().unwrap_or(url))],
            ..Link::default()
        }),
        DocNode::Strong { text } => Node::Strong(Strong {
            children: vec![text_node(text)],
            ..Strong::default()
        }),
        DocNode::Emphasis { text } => Node::Emphasis(Emphasis {
            children: vec![text_node(text)],
            ..Emphasis::default()
        }),
        DocNode::InlineCode { text } => Node::InlineCode(InlineCode {
            value: text.clone(),
            ..InlineCode::default()
        }),
        DocNode::CodeBlock { .. } | DocNode::Paragraph { .. } => block_node(recorded),
    }
}

/// The doctree form of a block doc node.
fn block_node(recorded: &RecordedNode) -> Node {
    match &recorded.node {
        DocNode::CodeBlock { language, code } => Node::CodeBlock(CodeBlock {
            language: language.clone(),
            value: code.clone(),
            ..CodeBlock::default()
        }),
        DocNode::Paragraph { text } => Node::Paragraph(Paragraph {
            span: None,
            children: vec![text_node(text)],
        }),
        _ => Node::Paragraph(Paragraph {
            span: None,
            children: vec![inline_node(recorded)],
        }),
    }
}

/// The directives that are a code block: the language is their argument,
/// the code their content.
const CODE_DIRECTIVES: [&str; 3] = ["code-block", "code", "sourcecode"];

/// A located doc comment diagnostic as reported: a parser error is a
/// warning, as for unlocated doc comments (lint findings stay as found).
pub(crate) fn located(mut d: Diagnostic) -> Diagnostic {
    if !d.lint && d.severity == Severity::Error {
        d.severity = Severity::Warning;
    }
    d
}

/// Whether a line of `text`, a piece of a doc comment, is not from where
/// `origin` says the others are: it was copied from another comment.
fn has_copies(text: &str, origin: &Origin) -> bool {
    let mut at = 0;
    text.split('\n').any(|line| {
        let start = at + line.len() - line.trim_start().len();
        at += line.len() + 1;
        let holds = |s: &OriginSpan| (s.text.start as usize..s.text.end as usize).contains(&start);
        !line.trim().is_empty() && !origin.spans.iter().any(holds)
    })
}

/// The pieces of a doc comment that are markup to parse.
fn pieces(docs: &Docs) -> Vec<String> {
    let mut out = vec![docs.body.clone()];
    for entry in docs
        .params
        .iter()
        .chain(&docs.type_params)
        .chain(&docs.raises)
        .chain(&docs.attributes)
        .chain(&docs.returns)
        .chain(&docs.return_values)
        .chain(&docs.yields)
    {
        out.push(entry.text.clone());
    }
    out.extend(
        docs.examples
            .iter()
            .filter(|e| !e.code)
            .map(|e| e.text.clone()),
    );
    out.extend(docs.default.iter().filter(|d| !is_value(d)).cloned());
    out.extend(docs.sections.iter().map(|(_, t)| t.clone()));
    out.extend(docs.deprecated.iter().cloned());
    out.extend(docs.see_also.iter().filter(|s| is_markup(s)).cloned());
    out
}

/// Whether a default is a bare value (`3`), to show as code, and not
/// markup.
fn is_value(default: &str) -> bool {
    !default.contains(|c: char| c.is_whitespace() || c == '`' || c == TOKEN)
}

/// The ways an item's doc comment is shown.
struct Shown<'s> {
    /// A piece the parser read.
    parsed: &'s dyn Fn(&str) -> Vec<Node>,
    /// Text no parser reads, its references put back.
    inlines: &'s dyn Fn(&str) -> Vec<Node>,
    /// Text where no reference can be, as the comment has it.
    written: &'s dyn Fn(&str) -> String,
}

impl Shown<'_> {
    /// The item's default value: `Default: value`.
    fn default(&self, value: &str) -> Vec<Node> {
        let title = Node::Strong(Strong {
            span: None,
            children: vec![text("Default:")],
        });
        let mut nodes = if is_value(value) {
            Vec::new()
        } else {
            (self.parsed)(value)
        };
        if let Some(Node::Paragraph(p)) = nodes.first_mut() {
            p.children.splice(0..0, [title, text(" ")]);
            return nodes;
        }
        let mut children = vec![title];
        if is_value(value) {
            children.extend([text(" "), code(value)]);
        }
        nodes.insert(
            0,
            Node::Paragraph(Paragraph {
                span: None,
                children,
            }),
        );
        nodes
    }

    /// An entry's term: `name (type, in, optional, default: x)`; a type
    /// without a name stands alone.
    fn term(&self, entry: &Entry) -> Vec<Node> {
        let ty = entry.ty.as_ref().map(|ty| {
            if ty.contains(TOKEN) {
                (self.inlines)(ty)
            } else {
                vec![code(ty)]
            }
        });
        let mut notes: Vec<Vec<Node>> = Vec::new();
        let mut term = Vec::new();
        if let Some(name) = &entry.name {
            term.push(Node::Strong(Strong {
                span: None,
                children: vec![text((self.written)(name))],
            }));
            notes.extend(ty);
        } else {
            term.extend(ty.unwrap_or_default());
        }
        notes.extend(entry.direction.as_ref().map(|d| vec![text(d)]));
        if entry.optional {
            notes.push(vec![text("optional")]);
        }
        if let Some(value) = &entry.default {
            notes.push(vec![text("default: "), code(&(self.written)(value))]);
        }
        if !notes.is_empty() {
            for (i, note) in notes.into_iter().enumerate() {
                term.push(text(if i == 0 { " (" } else { ", " }));
                term.extend(note);
            }
            term.push(text(")"));
        }
        if term.is_empty() {
            // A return value with only a description.
            term.push(text(""));
        }
        term
    }

    /// The field `name`, a titled list of entries: their terms and
    /// descriptions. `None` without entries.
    fn entry_list(&self, name: &str, title: &str, entries: &[Entry]) -> Option<Node> {
        if entries.is_empty() {
            return None;
        }
        let mut items = Vec::new();
        for entry in entries {
            items.push(Node::DefinitionTerm(DefinitionTerm {
                span: None,
                children: self.term(entry),
            }));
            items.push(Node::DefinitionDescription(DefinitionDescription {
                span: None,
                children: (self.parsed)(&entry.text),
            }));
        }
        let list = Node::DefinitionList(DefinitionList {
            span: None,
            children: items,
        });
        Some(field(name, vec![field_title(title), list]))
    }
}

/// A custom block holding a hand-placed item.
pub(crate) fn api_item(language: &impl Language, item: &Item, children: Vec<Node>) -> Node {
    let path = names::written(&item.path);
    Node::Custom(Custom {
        span: None,
        kind: "api-item".into(),
        attrs: [
            ("item_kind".to_owned(), json!(item.kind.label())),
            ("name".to_owned(), json!(path.join(language.separator()))),
            ("scope".to_owned(), json!(path)),
            ("domain".to_owned(), json!(language.domain())),
        ]
        .into(),
        children,
    })
}

/// `part` of a path without the arguments of a specialization: `Vec` of
/// `Vec<bool>`.
fn template(part: &str) -> &str {
    match part.find('<') {
        Some(at) if at > 0 && !part.starts_with("operator") => &part[..at],
        _ => part,
    }
}

pub(crate) fn field_title(title: &str) -> Node {
    Node::Paragraph(Paragraph {
        span: None,
        children: vec![Node::Strong(Strong {
            span: None,
            children: vec![text(title)],
        })],
    })
}

pub(crate) fn code(value: &str) -> Node {
    Node::InlineCode(InlineCode {
        span: None,
        value: value.to_owned(),
    })
}

fn text_node(value: &str) -> Node {
    text(value)
}

/// A link from the page `from` to `anchor` on the page `to`.
pub(crate) fn link(from: &str, to: &str, anchor: Option<&str>, children: Vec<Node>) -> Node {
    let mut url = if from == to {
        String::new()
    } else {
        relative_path(from, to)
    };
    if let Some(anchor) = anchor {
        url.push('#');
        url.push_str(anchor);
    }
    Node::Link(Link {
        span: None,
        url,
        title: None,
        target: Some(LinkTarget {
            document: Some(to.to_owned()),
            anchor: anchor.map(str::to_owned),
            label: None,
            url: None,
        }),
        children,
    })
}
