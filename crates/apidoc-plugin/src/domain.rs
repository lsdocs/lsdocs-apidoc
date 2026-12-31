//! The domain's directives and roles in pages: object descriptions,
//! `module`, `auto`, and references.

use std::borrow::Cow;

use lsdocs_apidoc::index::{Entry, Resolved, end_of_arguments, split_name};
use lsdocs_apidoc::{DocStyle, Index, Item, ItemKind};
use lsdocs_plugin_sdk::doctree::{
    CodeBlock, Custom, Directive as DirectiveNode, Document, Node, PendingReference, Span, Text,
};
use lsdocs_plugin_sdk::protocol::Diagnostic;
use serde_json::{Value, json};

use crate::anchors::AnchorKey;
use crate::groups::GroupText;
use crate::render::MENTION;
use crate::render::{Block, Renderer, api_item, code, field_title, link};
use crate::showing::{self, Placed, Written};
use crate::syntax::style_named;
use crate::{
    Construct, Language, Opaque, Placement, ScopeKind, State, Vocabulary, is_of, names, parts,
    reexports, warning,
};

/// What a directive node of the domain is.
enum Directive {
    /// Describes a construct by hand.
    Describe(Construct),
    /// Places a construct's extracted documentation.
    Auto(Construct),
    /// Places a group's items.
    Group,
    /// Sets the current scope.
    SetScope,
}

fn directive(language: &impl Language, vocabulary: &Vocabulary, kind: &str) -> Option<Directive> {
    let (prefix, rest) = kind.split_once(':')?;
    if !vocabulary
        .prefixes(language.domain())
        .iter()
        .any(|p| p == prefix)
    {
        return None;
    }
    let rest = vocabulary.canonical_directive(rest);
    if vocabulary.scope_directive.as_deref() == Some(rest) {
        return Some(Directive::SetScope);
    }
    if rest == "auto-group" {
        return Some(Directive::Group);
    }
    if let Some(name) = rest.strip_prefix("auto-")
        && let Some(construct) = vocabulary.construct(name).filter(|c| c.auto)
    {
        return Some(Directive::Auto(construct.clone()));
    }
    vocabulary.construct(rest).cloned().map(Directive::Describe)
}

fn argument(c: &DirectiveNode) -> &str {
    c.argument.as_deref().unwrap_or_default()
}

fn flag(c: &DirectiveNode, name: &str) -> bool {
    c.options.contains_key(name)
}

fn option<'c>(c: &'c DirectiveNode, name: &str) -> Option<&'c str> {
    c.options.get(name)?.as_str()
}

/// The parts of `name`, written as `language` does.
fn parts(language: &impl Language, name: &str) -> Vec<String> {
    split_name(&language.read_name(name))
}

/// The scope an object directive's item is in: its `:module:` option, or
/// the page's current scope.
fn object_scope(language: &impl Language, c: &DirectiveNode, scope: &[String]) -> Vec<String> {
    match option(c, "module") {
        Some(module) => parts(language, module),
        None => scope.to_vec(),
    }
}

/// The item the object directive `c` of `construct` describes, written in
/// `scope`; `None` if its signature makes no sense. In the content of
/// `enclosing`, its name may repeat the end of that one's: `Square.scale`
/// in `Square` is `scale`.
fn described_item(
    language: &impl Language,
    construct: &Construct,
    c: &DirectiveNode,
    scope: &[String],
    enclosing: &[String],
) -> Option<Item> {
    let outer = object_scope(language, c, scope);
    let mut item = language.describe(construct, argument(c), &outer)?;
    if outer == enclosing
        && let Some(name) = item.path.strip_prefix(enclosing)
        && let Some(repeated) = (1..name.len())
            .rev()
            .find(|&len| enclosing.ends_with(&name[..len]))
    {
        item.path.drain(outer.len()..outer.len() + repeated);
    }
    Some(item)
}

/// What a page's walk finds: the items it describes and those it places.
#[derive(Default)]
struct Found {
    described: Vec<Described>,
    placed: Vec<Placement>,
}

/// The items `document` describes by hand (object directives without
/// `:noindex:`), with their kinds.
pub(crate) fn described(language: &impl Language, document: &Document) -> Vec<Described> {
    walk_page(language, document).described
}

/// The items `document`'s auto directives place, in page order, each with
/// the scope it is written in.
pub(crate) fn placed(language: &impl Language, document: &Document) -> Vec<Placement> {
    walk_page(language, document).placed
}

/// Walks `document`'s directives of `language`'s domain, tracking scope.
fn walk_page(language: &impl Language, document: &Document) -> Found {
    walk_nodes(language, &document.children, &[])
}

/// The items a placed doc comment's `nodes` describe and place, its
/// directives written in the scope of its item, `scope`, whose anchor is
/// `anchor`.
pub(crate) fn found_in(
    language: &impl Language,
    nodes: &[Node],
    scope: &[String],
    anchor: &str,
) -> (Vec<Described>, Vec<Placement>) {
    let mut found = walk_nodes(language, nodes, scope);
    for placement in &mut found.placed {
        placement.within = Some(scope.to_vec());
        placement.within_anchor = Some(anchor.to_owned());
    }
    (found.described, found.placed)
}

/// The items the `nodes` of a group's text describe and place, its names
/// looked up in `scope`: the directive `of` shows it, whose anchor is
/// `anchor`, where it is.
pub(crate) fn found_in_group(
    language: &impl Language,
    nodes: &[Node],
    scope: &[String],
    anchor: &str,
    of: &Placement,
) -> (Vec<Described>, Vec<Placement>) {
    let mut found = walk_nodes(language, nodes, scope);
    for placement in &mut found.placed {
        placement.within.clone_from(&of.within);
        placement.within_anchor.clone_from(&of.within_anchor);
        placement.within_text = Some(anchor.to_owned());
    }
    (found.described, found.placed)
}

/// Walks `nodes`, in `scope`, for `language`'s directives.
fn walk_nodes(language: &impl Language, nodes: &[Node], scope: &[String]) -> Found {
    /// `enclosing` is the item whose content `nodes` are (empty on the
    /// page itself): a scope construct in it is named inside it.
    fn walk(
        language: &impl Language,
        vocabulary: &Vocabulary,
        nodes: &[Node],
        scope: &mut Vec<String>,
        enclosing: &[String],
        out: &mut Found,
    ) {
        for node in nodes {
            let Node::Directive(c) = node else {
                walk(language, vocabulary, node.children(), scope, enclosing, out);
                continue;
            };
            match directive(language, vocabulary, &c.name) {
                Some(Directive::SetScope) => {
                    *scope = parts(language, argument(c));
                }
                Some(Directive::Describe(construct)) if construct.scope == ScopeKind::Names => {
                    let named = nested_name(language, enclosing, argument(c));
                    if !flag(c, "noindex") {
                        out.described
                            .push((named.clone(), construct.kind, Some(construct.name)));
                    }
                    if c.children.is_empty() {
                        *scope = named;
                    } else {
                        walk(
                            language,
                            vocabulary,
                            &c.children,
                            &mut named.clone(),
                            &named,
                            out,
                        );
                    }
                }
                Some(Directive::Describe(construct)) if construct.scope == ScopeKind::Page => {
                    if !flag(c, "noindex") {
                        out.described.push((
                            vec![argument(c).to_owned()],
                            construct.kind,
                            Some(construct.name),
                        ));
                    }
                    walk(language, vocabulary, &c.children, scope, enclosing, out);
                }
                Some(Directive::Describe(construct)) => {
                    match described_item(language, &construct, c, scope, enclosing) {
                        Some(item) => {
                            if !flag(c, "noindex") {
                                out.described.push((
                                    item.path.clone(),
                                    item.kind.clone(),
                                    item.construct.clone(),
                                ));
                            }
                            let mut inner = item.path.clone();
                            walk(
                                language,
                                vocabulary,
                                &c.children,
                                &mut inner,
                                &item.path,
                                out,
                            );
                        }
                        None => walk(language, vocabulary, &c.children, scope, enclosing, out),
                    }
                }
                Some(Directive::Auto(construct)) => {
                    out.placed
                        .push(placement(language, c, Some(construct.name), scope, None));
                }
                Some(Directive::Group) => {
                    out.placed.push(placement(language, c, None, scope, None));
                }
                None => walk(language, vocabulary, &c.children, scope, enclosing, out),
            }
        }
    }
    let vocabulary = language.vocabulary();
    let mut out = Found::default();
    walk(
        language,
        &vocabulary,
        nodes,
        &mut scope.to_vec(),
        scope,
        &mut out,
    );
    out
}

/// What the auto directive `c` of `construct` places, or `auto-group` for
/// `None`, written in `scope` and, in a doc comment, `within` its item.
fn placement(
    language: &impl Language,
    c: &DirectiveNode,
    construct: Option<String>,
    scope: &[String],
    within: Option<&Placed>,
) -> Placement {
    Placement {
        domain: language.domain().to_owned(),
        name: argument(c).trim().to_owned(),
        group: construct.is_none(),
        construct: construct.unwrap_or_else(|| "group".to_owned()),
        scope: scope.to_vec(),
        within: within.map(|item| item.key.1.clone()),
        within_anchor: within.map(|item| item.written.anchor.clone()),
        within_text: None,
        members: either(c, "with-members", "no-members"),
        preset: Opaque(preset(c).unwrap_or_default()),
        summary: either(c, "with-summary", "no-summary"),
        text: either(c, "with-text", "no-text"),
        generated: false,
        span: Opaque(c.span),
    }
}

/// Whether the directive `c` has the flag `yes` or the flag `no`, which
/// comes first; `None` for neither.
fn either(c: &DirectiveNode, yes: &str, no: &str) -> Option<bool> {
    if flag(c, no) {
        Some(false)
    } else {
        flag(c, yes).then_some(true)
    }
}

/// The dialect preset the auto directive `c` sets; an error says it is
/// none.
fn preset(c: &DirectiveNode) -> Result<Option<DocStyle>, String> {
    let name = c.options.get("dialect-preset").and_then(Value::as_str);
    name.map(str::trim)
        .filter(|name| !name.is_empty())
        .map(style_named)
        .transpose()
}

/// The name of a scope construct written `argument` in the content of
/// `enclosing`: inside it (a namespace in a namespace); on the page
/// itself, as written (modules are named in full).
fn nested_name(language: &impl Language, enclosing: &[String], argument: &str) -> Vec<String> {
    enclosing
        .iter()
        .cloned()
        .chain(parts(language, argument))
        .collect()
}

/// Expands the domain's directives in `document`: object and module
/// directives, and each auto directive, rendered from the extracted items
/// with the doc comments `generate` parsed for this page; the directives
/// in those doc comments are expanded in turn. Returns whether it placed
/// any: their doc comments may hold directives of other domains.
pub(crate) async fn expand_page<L: Language>(
    language: &L,
    state: &State,
    renderer: &Renderer<'_, L>,
    document: &mut Document,
    diagnostics: &mut Vec<Diagnostic>,
) -> bool {
    let page = document.source.clone();
    let parsed = state.parsed_for(&page);
    let children = std::mem::take(&mut document.children);
    let mut walk = Expansion {
        language,
        vocabulary: language.vocabulary(),
        state,
        renderer,
        parsed,
        page: &page,
        showing: Vec::new(),
        placed: false,
        diagnostics: Vec::new(),
    };
    document.children = walk.nodes(children, Vec::new(), None).await;
    document.sources = renderer.sources();
    diagnostics.append(&mut walk.diagnostics);
    diagnostics.extend(renderer.take_diagnostics());
    walk.placed
}

/// What the nodes being expanded are in.
#[derive(Clone, Copy)]
struct Around<'a> {
    /// What their names may repeat the end of: the path of an item or a
    /// module.
    names: &'a [String],
    /// The path of the item they are shown in.
    item: Option<&'a [String]>,
}

impl<'a> Around<'a> {
    /// In the item at `path`.
    fn item(path: &'a [String]) -> Self {
        Self {
            names: path,
            item: Some(path),
        }
    }
}

/// One page's expansion.
struct Expansion<'a, L: Language> {
    language: &'a L,
    vocabulary: Vocabulary,
    state: &'a State,
    renderer: &'a Renderer<'a, L>,
    /// The doc comments parsed for the page: by `generate`, and here
    /// what it did not parse.
    parsed: crate::render::Parsed,
    page: &'a str,
    /// The items whose blocks are being expanded, outermost first: one a
    /// doc comment places inside itself is not shown again.
    showing: Vec<String>,
    /// Whether an item was placed.
    placed: bool,
    diagnostics: Vec<Diagnostic>,
}

impl<L: Language> Expansion<'_, L> {
    /// Reports `diagnostic`, on the page or in a doc comment, `written`
    /// there: one being placed, or, for what another domain or an earlier
    /// pass placed, one its span is in.
    fn report(&mut self, written: Option<&Written>, diagnostic: Diagnostic) {
        let in_docs =
            !self.showing.is_empty() || diagnostic.span.is_some_and(|s| s.source.is_some());
        self.diagnostics.extend(match written.filter(|_| in_docs) {
            Some(written) => written.locate(diagnostic),
            None => Some(diagnostic),
        });
    }

    /// `nodes`, in `scope` and shown in the item at `within`, expanded.
    fn nodes(
        &mut self,
        nodes: Vec<Node>,
        scope: Vec<String>,
        within: Option<Vec<String>>,
    ) -> lsdocs_plugin_sdk::BoxFuture<'_, Vec<Node>> {
        Box::pin(async move {
            let language = self.language;
            let domain = language.domain();
            let mut inner = scope.clone();
            let mut problems = Vec::new();
            let around = Around {
                names: &scope,
                item: within.as_deref(),
            };
            let nodes = expand(
                language,
                &self.vocabulary,
                nodes,
                &mut inner,
                around,
                &[],
                &mut problems,
            );
            for (written, problem) in problems {
                self.report(written.as_ref(), problem);
            }
            let mut autos = Vec::new();
            collect_autos(domain, &nodes, &mut autos);
            let mut rendered = Vec::new();
            for auto in autos {
                let Auto {
                    mut placement,
                    grouped,
                    inside,
                    within,
                    written,
                } = auto;
                placement.fill(&self.renderer.defaults);
                let (span, construct, name) =
                    (placement.span.0, &placement.construct, &placement.name);
                let found = showing::resolve(language, self.state, &self.vocabulary, &placement);
                // Not a text in itself.
                let described = placement
                    .has_text()
                    .then(|| showing::description(self.state, &placement))
                    .filter(|d| {
                        let is_shown = |text: &GroupText| {
                            self.showing.contains(&text.anchor) || inside.contains(&text.key())
                        };
                        !d.text.as_ref().is_some_and(is_shown)
                    })
                    .unwrap_or_default();
                let items = match found {
                    Ok(items) => items,
                    // The text may place other groups.
                    Err(AutoMiss::EmptyGroup) if described.text.is_some() => Vec::new(),
                    Err(miss) => {
                        let what = match miss {
                            AutoMiss::WrongConstruct(is) => format!(
                                "{name:?} is {} {is}, not {} {construct}",
                                crate::article(&is),
                                crate::article(construct),
                            ),
                            AutoMiss::NoItem => format!("no item named {name:?}"),
                            AutoMiss::EmptyGroup => match &placement.within {
                                Some(within) => format!(
                                    "no item in group `{name}` among the members of `{}`",
                                    within.join(language.separator())
                                ),
                                None => format!("no item in group `{name}`"),
                            },
                        };
                        self.report(
                            written.as_ref(),
                            warning(span, format!("{domain}:auto-{construct}: {what}")),
                        );
                        rendered.push(Vec::new());
                        continue;
                    }
                };
                let renderer = self.renderer.with_preset(placement.preset.0);
                let mut blocks = Vec::new();
                blocks.extend(described.title.as_deref().map(field_title));
                if let Some(shown) = &described.text {
                    let text = &shown.item;
                    let more = renderer.parse_docs(&[text], self.page, &self.parsed).await;
                    self.parsed.extend(more);
                    let owner = self.state.owners.0.0.get(&shown.key());
                    let written = Written {
                        anchor: shown.anchor.clone(),
                        file: renderer.file(text),
                        elsewhere: owner.is_some_and(|owner| owner.page != self.page),
                        preset: placement.preset.0,
                    };
                    let index = &self.state.index.0;
                    let nodes =
                        renderer.documentation(text, self.page, &self.parsed, index, &written);
                    // Its names are in its scope, and those after it in
                    // the directive's.
                    let mut children = vec![scope_marker(None, domain, &text.path)];
                    children.extend(nodes);
                    children.push(scope_marker(None, domain, &placement.scope));
                    let block =
                        showing::group_text(domain, &text.path, children, grouped, &written);
                    self.placed = true;
                    self.showing.push(shown.anchor.clone());
                    let text = self.nodes(vec![block], text.path.clone(), within.clone());
                    blocks.extend(text.await);
                    self.showing.pop();
                }
                fill_spans(&mut blocks, span);
                if placement.has_summary() && placement.group && !items.is_empty() {
                    let (page, state) = (self.page, self.state);
                    let mut summary = renderer
                        .group_summary(&items, page, state, &self.parsed)
                        .await;
                    fill_spans(&mut summary, span);
                    blocks.extend(summary);
                }
                for item in items {
                    // Placed inside its own doc comment: not shown again.
                    let key = self.state.anchors.0.key(domain, item);
                    if self.showing.contains(&key.1) || inside.contains(&key) {
                        continue;
                    }
                    self.placed = true;
                    let shown = self.state.listing(placement.preset.0).placed_items(
                        item,
                        domain,
                        placement.has_members(),
                    );
                    let more = renderer.parse_docs(&shown, self.page, &self.parsed).await;
                    self.parsed.extend(more);
                    let summary = if placement.has_summary() && !placement.group {
                        renderer
                            .member_summary(item, self.page, self.state, &self.parsed)
                            .await
                    } else {
                        Vec::new()
                    };
                    let block = renderer.auto(
                        item,
                        Block {
                            members: placement.has_members(),
                            grouped,
                            summary,
                            within: within.clone(),
                        },
                        self.page,
                        self.state,
                        &self.parsed,
                    );
                    let depth = self.showing.len();
                    let anchors = &self.state.anchors.0;
                    self.showing
                        .extend(shown.iter().map(|i| anchors.of(domain, i)));
                    let mut expanded = self.nodes(vec![block], item.path.clone(), None).await;
                    fill_spans(&mut expanded, span);
                    self.showing.truncate(depth);
                    blocks.extend(expanded);
                }
                rendered.push(blocks);
            }
            let mut rendered = rendered.into_iter();
            replace_autos(domain, nodes, &mut rendered, 0)
        })
    }
}

/// Gives those of `nodes` and all below them that have no span that of the
/// node they are in, or else `span`, that of the directive that placed
/// them. Not the links in code: a link with the directive's span is what an
/// editor takes the directive to lead to, and that is no type in a signature.
fn fill_spans(nodes: &mut [Node], span: Option<Span>) {
    for node in nodes {
        let own = node.span().or(span);
        *node.span_mut() = own;
        if matches!(node, Node::CodeBlock(_)) {
            continue;
        }
        if let Some(children) = node.children_mut() {
            fill_spans(children, own);
        }
    }
}

/// Why an auto directive places nothing.
pub(crate) enum AutoMiss {
    /// No extracted item has the name.
    NoItem,
    /// The item is another construct: this one (or its kind's label).
    WrongConstruct(String),
    /// No item is in the group, or none of those it may place.
    EmptyGroup,
}

/// The extracted item of `language` an auto directive of `construct` names
/// `name` in `scope`: at that path, else resolved in the scope. It must
/// fit the construct: the first construct of a kind is its generic one
/// and takes any item of that kind (`auto-method` a class method); a
/// finer one takes only its own construct, or an item no finer than its
/// kind.
pub(crate) fn find_auto<'s>(
    language: &impl Language,
    state: &'s State,
    vocabulary: &Vocabulary,
    name: &str,
    scope: &[String],
    construct: &str,
) -> Result<&'s Item, AutoMiss> {
    let wanted = vocabulary.construct(construct);
    // A header's name is whole: `rect.h` is not the member `h` of `rect`.
    let whole = wanted.is_some_and(|c| c.scope == ScopeKind::Page);
    let domain = language.domain();
    let kinds = match whole {
        true => Vec::new(),
        false => language.kinds_in_name(name),
    };
    let name = if whole {
        Cow::Borrowed(name)
    } else {
        language.read_name(name)
    };
    let path = if whole {
        vec![name.clone().into_owned()]
    } else {
        split_name(&name)
    };
    let find = |path: &[String]| {
        let mut found = state.find(domain, path);
        found.retain(|item| is_of(&kinds, &item.kind));
        found.sort_by_key(|item| kinds.iter().position(|kind| *kind == item.kind));
        found
    };
    let accept = |e: &Entry| is_of(&kinds, &e.kind);
    let mut found = find(&path);
    if found.is_empty()
        && !whole
        && let Resolved::Found(entry) = state.extracted.0.resolve(domain, &name, scope, &accept)
    {
        found = find(&entry.path);
    }
    let generic = |wanted: &Construct| {
        vocabulary
            .constructs
            .iter()
            .find(|c| c.kind == wanted.kind)
            .is_some_and(|c| c.name == wanted.name)
    };
    let fits = |item: &Item| match (&item.construct, wanted) {
        // What it is is not known.
        (None, _) if item.reexport_of.is_some() => true,
        (_, None) => true,
        (Some(made), Some(wanted)) => {
            *made == wanted.name || (item.kind == wanted.kind && generic(wanted))
        }
        (None, Some(wanted)) => item.kind == wanted.kind,
    };
    let first = found.first().ok_or(AutoMiss::NoItem)?;
    found
        .iter()
        .find(|item| fits(item))
        .copied()
        .ok_or_else(|| {
            AutoMiss::WrongConstruct(
                first
                    .construct
                    .clone()
                    .unwrap_or_else(|| first.kind.label().to_owned()),
            )
        })
}

/// Resolves `language`'s references in `document`, each in the scope it
/// is written in (its domain's `api-scope` markers and `api-item`s). Run
/// after every domain's [`expand_page`], so the doc comments an auto
/// directive of any domain placed are there; the markers stay for the
/// other domains' passes ([`strip_scope_markers`] removes them).
pub(crate) fn resolve_page(
    language: &impl Language,
    lookup: &Lookup<'_>,
    document: &mut Document,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let page = document.source.clone();
    let vocabulary = language.vocabulary();
    let mut children = std::mem::take(&mut document.children);
    resolve_scoped(
        language,
        &vocabulary,
        lookup,
        &mut children,
        &page,
        &mut Vec::new(),
        diagnostics,
    );
    document.children = children;
}

/// Removes the `api-scope` markers of `domains`, once each has resolved.
/// Another plugin's stay: its roles resolve after.
pub(crate) fn strip_scope_markers(nodes: &mut Vec<Node>, domains: &[&str]) {
    nodes.retain(|n| {
        !matches!(n, Node::Custom(c)
            if c.kind == "api-scope" && domains.iter().any(|d| of_domain(c, d)))
    });
    for node in nodes.iter_mut() {
        if let Some(children) = node.children_mut() {
            strip_scope_markers(children, domains);
        }
    }
}

/// Whether a marker or item node belongs to `domain` (one without a
/// domain belongs to every domain).
fn of_domain(c: &Custom, domain: &str) -> bool {
    c.attrs
        .get("domain")
        .and_then(Value::as_str)
        .is_none_or(|d| d == domain)
}

/// Object and module directives to their nodes; `auto` to placeholders
/// holding what they place. `inside` is the placed items `nodes` are in,
/// outermost first; each diagnostic comes with where the doc comment of the
/// innermost is.
fn expand(
    language: &impl Language,
    vocabulary: &Vocabulary,
    nodes: Vec<Node>,
    scope: &mut Vec<String>,
    around: Around<'_>,
    inside: &[Placed],
    diagnostics: &mut Vec<(Option<Written>, Diagnostic)>,
) -> Vec<Node> {
    let mut out = Vec::with_capacity(nodes.len());
    for mut node in nodes {
        let Node::Directive(c) = &mut node else {
            let is_item = matches!(&node, Node::Custom(c) if c.kind == "api-item");
            // A placed item's block: its doc comment is in its scope.
            let item_scope = match &node {
                // Of any domain: `generate` scopes them the same way.
                Node::Custom(c) if c.kind == "api-item" || showing::is_group_text(c) => c
                    .attrs
                    .get("scope")
                    .and_then(|s| serde_json::from_value::<Vec<String>>(s.clone()).ok()),
                _ => None,
            };
            let mut inside = inside.to_vec();
            let mut comment_scope = None;
            if let Node::Custom(c) = &node {
                inside.extend(showing::placed(c));
                if let Some(written) = showing::written_of_overload(c) {
                    if let Some(item) = inside.last_mut() {
                        item.written = written;
                    }
                    // The next comment starts in the item's scope.
                    comment_scope = Some(scope.clone());
                }
            }
            let inside = inside.as_slice();
            if let Some(children) = node.children_mut() {
                let expanded = match item_scope {
                    Some(item) => expand(
                        language,
                        vocabulary,
                        std::mem::take(children),
                        &mut item.clone(),
                        match is_item {
                            true => Around::item(&item),
                            false => Around {
                                names: &item,
                                ..around
                            },
                        },
                        inside,
                        diagnostics,
                    ),
                    None => expand(
                        language,
                        vocabulary,
                        std::mem::take(children),
                        scope,
                        around,
                        inside,
                        diagnostics,
                    ),
                };
                *children = expanded;
            }
            if let Some(before) = comment_scope
                && let Some(children) = node.children_mut()
                && *scope != before
            {
                children.push(scope_marker(None, language.domain(), &before));
                *scope = before;
            }
            out.push(node);
            continue;
        };
        match directive(language, vocabulary, &c.name) {
            Some(Directive::SetScope) => {
                *scope = parts(language, argument(c));
                out.push(scope_marker(c.span, language.domain(), scope));
            }
            Some(Directive::Describe(construct)) if construct.scope == ScopeKind::Names => {
                let named = nested_name(language, around.names, argument(c));
                if !flag(c, "noindex") {
                    out.push(crate::object_target(
                        language,
                        &construct.object_type,
                        &named,
                        lsdocs_apidoc::anchor(language.domain(), &named),
                        c.span,
                    ));
                }
                out.push(scope_marker(c.span, language.domain(), &named));
                let children = std::mem::take(&mut c.children);
                if children.is_empty() {
                    // Without content, the current scope until the next.
                    *scope = named;
                } else {
                    // With content, the scope of that content only.
                    out.extend(expand(
                        language,
                        vocabulary,
                        children,
                        &mut named.clone(),
                        Around {
                            names: &named,
                            ..around
                        },
                        inside,
                        diagnostics,
                    ));
                    out.push(scope_marker(c.span, language.domain(), scope));
                }
            }
            Some(Directive::Describe(construct)) if construct.scope == ScopeKind::Page => {
                // A page's subject (a header): documented, qualifying no name.
                if !flag(c, "noindex") {
                    out.push(crate::object_target(
                        language,
                        &construct.object_type,
                        &[argument(c).to_owned()],
                        lsdocs_apidoc::anchor(language.domain(), &[argument(c).to_owned()]),
                        c.span,
                    ));
                }
                let children = std::mem::take(&mut c.children);
                out.extend(expand(
                    language,
                    vocabulary,
                    children,
                    scope,
                    around,
                    inside,
                    diagnostics,
                ));
            }
            Some(Directive::Describe(construct)) => {
                let Some(item) = described_item(language, &construct, c, scope, around.names)
                else {
                    let problem = warning(
                        c.span,
                        format!("{}: cannot read the signature {:?}", c.name, argument(c)),
                    );
                    diagnostics.push((inside.last().map(|p| p.written.clone()), problem));
                    continue;
                };
                let mut children = Vec::new();
                if !flag(c, "noindex") {
                    children.push(crate::object_target(
                        language,
                        &vocabulary.object_type(
                            language.domain(),
                            &item.kind,
                            item.construct.as_deref(),
                        ),
                        &item.path,
                        lsdocs_apidoc::anchor(language.domain(), &item.path),
                        c.span,
                    ));
                }
                let value = language.signature(&item);
                let names = parts::names_at(language, &item, 0, &value);
                let code = CodeBlock {
                    span: c.span,
                    language: Some(language.code_language().to_owned()),
                    value,
                    ..CodeBlock::default()
                };
                let mut signature = parts::signature(code, names.into_iter().collect());
                *signature.span_mut() = c.span;
                children.push(signature);
                let mut inner = item.path.clone();
                let body = parts::body(expand(
                    language,
                    vocabulary,
                    std::mem::take(&mut c.children),
                    &mut inner,
                    Around::item(&item.path),
                    inside,
                    diagnostics,
                ));
                children.extend(body.map(|mut body| {
                    *body.span_mut() = c.span;
                    body
                }));
                let mut node = api_item(language, &item, children);
                if !flag(c, "noindex") {
                    let title = names::title(&item.path, around.item, language.separator());
                    parts::list(&mut node, &title);
                }
                *node.span_mut() = c.span;
                out.push(node);
            }
            Some(found @ (Directive::Auto(_) | Directive::Group)) => {
                let construct = match found {
                    Directive::Auto(construct) => Some(construct.name),
                    _ => None,
                };
                // A group's text is where the directive showing it is.
                let within = inside.iter().rev().find(|p| !p.is_group);
                let mut placement = placement(language, c, construct, scope, within);
                let text = inside.last().filter(|p| p.is_group);
                placement.within_text = text.map(|p| p.written.anchor.clone());
                let written = inside.last().map(|p| p.written.clone());
                if let Err(unknown) = preset(c) {
                    let message = format!("{}: unknown `dialect-preset` {unknown}", c.name);
                    diagnostics.push((written.clone(), warning(c.span, message)));
                }
                let of_comment = written.as_ref().and_then(|w| w.preset);
                placement.preset.0 = placement.preset.0.or(of_comment);
                let auto = Auto {
                    // What a doc comment places ranks as its item.
                    grouped: inside.last().map_or(placement.group, |p| p.grouped),
                    placement,
                    inside: inside.iter().map(Placed::anchor_key).collect(),
                    within: around.item.map(<[String]>::to_vec),
                    written,
                };
                out.push(Node::Custom(Custom {
                    span: c.span,
                    kind: "api-auto".into(),
                    attrs: [
                        ("domain".to_owned(), json!(language.domain())),
                        ("auto".to_owned(), json!(auto)),
                    ]
                    .into(),
                    children: Vec::new(),
                }));
            }
            None => {
                let children = std::mem::take(&mut c.children);
                c.children = expand(
                    language,
                    vocabulary,
                    children,
                    scope,
                    around,
                    inside,
                    diagnostics,
                );
                out.push(node);
            }
        }
    }
    out
}

/// An auto directive's placeholder.
#[derive(serde::Serialize, serde::Deserialize)]
struct Auto {
    placement: Placement,
    /// Whether what it places ranks as placed by a group.
    grouped: bool,
    /// The placed items it is in the doc comments of.
    inside: Vec<AnchorKey>,
    /// The path of the item it is in, one described by hand included.
    within: Option<Vec<String>>,
    /// Where the innermost's doc comment is.
    written: Option<Written>,
}

/// Where a domain's references are looked up: the plugin's index (every
/// domain of its family), the domains a miss falls back to, in order, and
/// whether unprefixed roles are this domain's (`primary`).
pub(crate) struct Lookup<'a> {
    pub index: &'a Index,
    pub fallbacks: &'a [String],
    pub bare: bool,
}

impl<'a> Lookup<'a> {
    /// A lookup in `index`, falling back to `fallbacks`, taking
    /// unprefixed roles.
    pub fn new(index: &'a Index, fallbacks: &'a [String]) -> Self {
        Self {
            index,
            fallbacks,
            bare: true,
        }
    }

    /// Whether unprefixed roles are this domain's.
    pub fn bare(mut self, bare: bool) -> Self {
        self.bare = bare;
        self
    }
}

/// A described item: its path, kind and construct.
pub(crate) type Described = (Vec<String>, ItemKind, Option<String>);

/// A marker: references after it are in `scope`.
fn scope_marker(span: Option<Span>, domain: &str, scope: &[String]) -> Node {
    Node::Custom(Custom {
        span,
        kind: "api-scope".into(),
        attrs: [
            ("scope".to_owned(), json!(scope)),
            ("domain".to_owned(), json!(domain)),
        ]
        .into(),
        children: Vec::new(),
    })
}

/// Whether the object type `t` is only ever the object type of a construct
/// whose links show `()` (a function, method or constructor).
fn callable_type(vocabulary: &Vocabulary, t: &str) -> bool {
    let mut of = vocabulary.constructs.iter().filter(|c| c.object_type == t);
    of.next().is_some_and(|c| c.kind.links_with_parentheses())
        && of.all(|c| c.kind.links_with_parentheses())
}

/// Whether every object type in `takes` is a callable one, so an
/// unresolved reference shows `()`.
fn callable(vocabulary: &Vocabulary, takes: &[String]) -> bool {
    !takes.is_empty() && takes.iter().all(|t| callable_type(vocabulary, t))
}

/// Whether some object type in `takes` is a callable one: only such a
/// role shows `()` after a callable target (`obj`, taking any kind, never
/// does, as Sphinx's `:obj:` does not).
fn names_callables(vocabulary: &Vocabulary, takes: &[String]) -> bool {
    takes.iter().any(|t| callable_type(vocabulary, t))
}

fn collect_autos(domain: &str, nodes: &[Node], out: &mut Vec<Auto>) {
    for node in nodes {
        if let Node::Custom(c) = node
            && c.kind == "api-auto"
            && of_domain(c, domain)
        {
            let auto = c
                .attrs
                .get("auto")
                .and_then(|a| serde_json::from_value(a.clone()).ok());
            out.extend(auto);
            continue;
        }
        collect_autos(domain, node.children(), out);
    }
}

/// `nodes` with each of the domain's placeholders replaced by the next of
/// `rendered`, its headings nested below `level`, that of the section
/// `nodes` are in (0 outside any).
fn replace_autos(
    domain: &str,
    nodes: Vec<Node>,
    rendered: &mut impl Iterator<Item = Vec<Node>>,
    level: u8,
) -> Vec<Node> {
    let mut out = Vec::with_capacity(nodes.len());
    for mut node in nodes {
        if let Node::Custom(c) = &node
            && c.kind == "api-auto"
            && of_domain(c, domain)
        {
            let mut placed = rendered.next().unwrap_or_default();
            nest(&mut placed, level);
            out.extend(placed);
            continue;
        }
        let level = match &node {
            Node::Section(s) => match s.children.first() {
                Some(Node::Heading(title)) => title.level,
                _ => level,
            },
            _ => level,
        };
        if let Some(children) = node.children_mut() {
            let replaced = replace_autos(domain, std::mem::take(children), rendered, level);
            *children = replaced;
        }
        out.push(node);
    }
    out
}

/// The deepest heading level there is.
const DEEPEST: u8 = 6;

/// Gives the headings in `nodes` the levels they have in a section of
/// `level` (0: in none): each section one deeper than the one it is in.
fn nest(nodes: &mut [Node], level: u8) {
    let inner = level.saturating_add(1).min(DEEPEST);
    for node in nodes {
        match node {
            Node::Section(section) => {
                let rest = match section.children.split_first_mut() {
                    Some((Node::Heading(title), rest)) => {
                        title.level = inner;
                        rest
                    }
                    _ => &mut section.children[..],
                };
                nest(rest, inner);
            }
            Node::Heading(heading) => heading.level = inner,
            _ => {
                if let Some(children) = node.children_mut() {
                    nest(children, level);
                }
            }
        }
    }
}

/// Resolves references, tracking scope: an `api-scope` marker sets it for
/// what follows (and is removed), an `api-item` for its children.
fn resolve_scoped(
    language: &impl Language,
    vocabulary: &Vocabulary,
    lookup: &Lookup<'_>,
    nodes: &mut Vec<Node>,
    page: &str,
    scope: &mut Vec<String>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut i = 0;
    while i < nodes.len() {
        if let Node::Custom(c) = &nodes[i]
            && c.kind == "api-scope"
        {
            if of_domain(c, language.domain()) {
                *scope = c
                    .attrs
                    .get("scope")
                    .and_then(|s| serde_json::from_value(s.clone()).ok())
                    .unwrap_or_default();
            }
            i += 1;
            continue;
        }
        let item_scope = match &nodes[i] {
            Node::Custom(c) if c.kind == "api-item" && of_domain(c, language.domain()) => c
                .attrs
                .get("scope")
                .and_then(|s| serde_json::from_value::<Vec<String>>(s.clone()).ok()),
            _ => None,
        };
        if let Node::Custom(c) = &mut nodes[i]
            && c.kind == MENTION
            && of_domain(c, language.domain())
        {
            let resolved = mention(language, lookup, c, page, scope);
            let len = resolved.len();
            nodes.splice(i..=i, resolved);
            i += len;
            continue;
        }
        if let Node::Link(link) = &mut nodes[i] {
            // A link holds no other.
            unwrap_mentions(&mut link.children);
        }
        if let Some(replacement) = role(
            language,
            vocabulary,
            lookup,
            &nodes[i],
            page,
            scope,
            diagnostics,
        ) {
            let len = replacement.len();
            nodes.splice(i..=i, replacement);
            i += len;
            continue;
        }
        if let Some(children) = nodes[i].children_mut() {
            match item_scope {
                Some(mut inner) => resolve_scoped(
                    language,
                    vocabulary,
                    lookup,
                    children,
                    page,
                    &mut inner,
                    diagnostics,
                ),
                None => resolve_scoped(
                    language,
                    vocabulary,
                    lookup,
                    children,
                    page,
                    scope,
                    diagnostics,
                ),
            }
        }
        i += 1;
    }
}

/// Resolves the domain's references in `nodes`, all in `scope`.
pub(crate) fn resolve_roles(
    language: &impl Language,
    lookup: &Lookup<'_>,
    nodes: &mut Vec<Node>,
    page: &str,
    scope: &[String],
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut scope = scope.to_vec();
    let vocabulary = &language.vocabulary();
    resolve_scoped(
        language,
        vocabulary,
        lookup,
        nodes,
        page,
        &mut scope,
        diagnostics,
    );
    strip_scope_markers(nodes, &[language.domain()]);
}

/// A link to what `mention`, a [`MENTION`], names in a scope around it (its
/// own, or else `scope`), or its text.
fn mention(
    language: &impl Language,
    lookup: &Lookup<'_>,
    mention: &mut Custom,
    page: &str,
    scope: &[String],
) -> Vec<Node> {
    let written = std::mem::take(&mut mention.children);
    let target = mention.attrs.get("target").and_then(Value::as_str);
    let Some(target) = target else {
        return written;
    };
    let own: Option<Vec<String>> = mention
        .attrs
        .get("scope")
        .and_then(|s| serde_json::from_value(s.clone()).ok());
    let scope = own.as_deref().unwrap_or(scope);
    let name = target.strip_suffix("()");
    let kinds = language.kinds_in_name(name.unwrap_or(target));
    let accept = |e: &Entry| name.is_none() || e.kind.links_with_parentheses();
    let name = &language.read_name(name.unwrap_or(target));
    let in_scope = |domain: &str, scope: &[String]| {
        let found = crate::resolve_kinds(&kinds, |is_kind| {
            let accept = |e: &Entry| accept(e) && is_kind(&e.kind);
            let found = lookup.index.in_scope(domain, name, scope, &accept);
            found.map_or(Resolved::Missing, Resolved::Found)
        });
        match found {
            Resolved::Found(entry) => Some(entry),
            _ => None,
        }
    };
    let found = in_scope(language.domain(), scope).or_else(|| {
        let mut fallbacks = lookup.fallbacks.iter();
        fallbacks.find_map(|domain| in_scope(domain, &[]))
    });
    match found {
        Some(entry) => vec![link(
            page,
            &entry.page,
            Some(&entry.anchor),
            vec![code(target)],
        )],
        None => written,
    }
}

/// Puts the text of the mentions in `nodes` in their place.
fn unwrap_mentions(nodes: &mut Vec<Node>) {
    for mut node in std::mem::take(nodes) {
        match node {
            Node::Custom(c) if c.kind == MENTION => nodes.extend(c.children),
            _ => {
                if let Some(children) = node.children_mut() {
                    unwrap_mentions(children);
                }
                nodes.push(node);
            }
        }
    }
}

/// A domain reference's replacement, if `node` is one.
fn role(
    language: &impl Language,
    vocabulary: &Vocabulary,
    lookup: &Lookup<'_>,
    node: &Node,
    page: &str,
    scope: &[String],
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Vec<Node>> {
    let Node::Role(c) = node else {
        return None;
    };
    let name = c.name.as_str();
    // `py:func`, `js:func` (the domain's alias), or `func` where the domain
    // is the primary one (such role nodes exist only if declared).
    let (written, role) = match name.split_once(':') {
        Some((prefix, role))
            if vocabulary
                .prefixes(language.domain())
                .iter()
                .any(|p| p == prefix) =>
        {
            (prefix, role)
        }
        Some(_) => return None,
        None if lookup.bare => (language.domain(), name),
        None => return None,
    };
    let takes = vocabulary.role(role)?.takes.clone();
    let raw = c.text.as_str();
    let (title, target) = split_title(raw);
    let explicit = title.is_some();
    let (short, target) = match target.strip_prefix('~') {
        Some(rest) => (true, rest.to_owned()),
        None => (false, target),
    };
    let shown_target = target.trim_start_matches('.');
    let target = language.read_name(shown_target);
    let target = target.trim_start_matches('.').to_owned();
    let kinds = language.kinds_in_name(shown_target);
    // A role of methods takes the property whose getter the name may be of. The
    // finest construct of a kind is its last: a role of functions is none of
    // class methods.
    let mut finest_first = vocabulary.constructs.iter().rev();
    let likeliest = finest_first.find(|c| kinds.first() == Some(&c.kind));
    let takes_likeliest = likeliest.is_some_and(|c| takes.contains(&c.object_type));
    let resolve_any = |domain: &str, scope: &[String], is_no_constructor: bool| {
        crate::resolve_kinds(&kinds, |is_kind| {
            let accept = |e: &Entry| {
                let is_taken = takes.is_empty()
                    || takes_likeliest && kinds[1..].contains(&e.kind)
                    || takes.contains(&e.object_type)
                    || domain != language.domain() && takes_kind(vocabulary, &takes, e);
                is_taken
                    && is_kind(&e.kind)
                    && !(is_no_constructor && e.kind == ItemKind::Constructor)
            };
            lookup.index.resolve(domain, &target, scope, &accept)
        })
    };
    // A constructor may have the name of its class, which that is first:
    // `Shape` in `Shape`.
    let may_be_class = !shown_target.ends_with(')') && split_name(&target).len() == 1;
    let resolve = |domain: &str, scope: &[String]| {
        let found = may_be_class.then(|| resolve_any(domain, scope, true));
        found
            .filter(|found| !matches!(found, Resolved::Missing))
            .unwrap_or_else(|| resolve_any(domain, scope, false))
    };
    let found = match resolve(language.domain(), scope) {
        Resolved::Found(entry) => Some(entry),
        Resolved::Ambiguous(entries) => {
            let names: Vec<String> = entries
                .iter()
                .map(|e| e.path.join(language.separator()))
                .collect();
            diagnostics.push(warning(
                c.span,
                format!(
                    "more than one target for {shown_target:?}: {}",
                    names.join(", ")
                ),
            ));
            entries.first().copied()
        }
        // Not this domain's: the first fallback domain that has it.
        Resolved::Missing => {
            lookup
                .fallbacks
                .iter()
                .find_map(|domain| match resolve(domain, &[]) {
                    Resolved::Found(entry) => Some(entry),
                    _ => None,
                })
        }
    };
    // What is exported of a module that was not read may be anything.
    let found = found.or_else(|| {
        let unknown =
            |e: &Entry| matches!(&e.kind, ItemKind::Other(kind) if kind == reexports::KIND);
        match lookup
            .index
            .resolve(language.domain(), &target, scope, &unknown)
        {
            Resolved::Found(entry) => Some(entry),
            _ => None,
        }
    });
    // `()` after a callable: for a role naming callables, the target's
    // own kind decides; a reference left unresolved, the role's (every
    // object type it takes callable).
    let callable = match found {
        Some(entry) => {
            // Only the item's own language has a say.
            let shows = entry.domain != language.domain()
                || language.shows_parentheses(&entry.kind, &entry.path);
            shows && entry.kind.links_with_parentheses() && names_callables(vocabulary, &takes)
        }
        None => {
            let path = split_name(&target);
            let mut taken = vocabulary
                .constructs
                .iter()
                .filter(|c| takes.contains(&c.object_type));
            callable(vocabulary, &takes)
                && taken.all(|c| language.shows_parentheses(&c.kind, &path))
        }
    };
    let shown = title.unwrap_or_else(|| {
        let mut shown = if short {
            // The found item's own last part, which may hold a separator
            // (`point.h`).
            found
                .and_then(|entry| entry.path.last().cloned())
                .or_else(|| split_name(&target).last().cloned())
                .unwrap_or_default()
        } else {
            shown_target.to_owned()
        };
        if callable && !shown.ends_with(')') {
            shown.push_str("()");
        }
        shown
    });
    let shown_node = match title_is_code(&shown) {
        true => code(&shown),
        false => Node::Text(Text {
            span: c.span,
            value: shown.clone(),
        }),
    };
    // One of the name, but not of the kind it says: other resolvers know
    // only the name, and would find that.
    let is_other = || {
        let accept = |e: &Entry| !kinds.contains(&e.kind);
        let found = || {
            let index = lookup.index;
            index.resolve(language.domain(), &target, scope, &accept)
        };
        !kinds.is_empty() && !matches!(found(), Resolved::Missing)
    };
    Some(match found {
        None if is_other() => {
            diagnostics.push(Diagnostic {
                code: Some("missing-reference".into()),
                ..warning(
                    c.span,
                    format!("no target for `{written}:{role}` `{shown_target}`"),
                )
            });
            vec![shown_node]
        }
        Some(entry) => {
            let mut node = link(page, &entry.page, Some(&entry.anchor), vec![shown_node]);
            *node.span_mut() = c.span;
            vec![node]
        }
        // Left for other resolvers (inventories); shown as is if none.
        None => vec![Node::PendingReference(PendingReference {
            span: c.span,
            domain: written.into(),
            role: role.into(),
            target,
            scope: scope.to_vec(),
            explicit,
            children: vec![shown_node],
            ..PendingReference::default()
        })],
    })
}

/// Whether a role that takes the object types `takes` takes the type `entry`,
/// of another domain, for its kind: that may have another object type there (a
/// C++ struct is a `class`). Only what is ordinary of its kind in both: not
/// the category of a class.
fn takes_kind(vocabulary: &Vocabulary, takes: &[String], entry: &Entry) -> bool {
    let mut constructs = vocabulary.constructs.iter();
    let ordinary = constructs.find(|c| c.kind == entry.kind);
    entry.kind.is_type()
        && entry.object_type == entry.kind.objtype(&entry.domain)
        && ordinary.is_some_and(|c| takes.contains(&c.object_type))
}

/// References show as code unless their text has spaces (a title).
fn title_is_code(shown: &str) -> bool {
    !shown.contains(' ')
}

/// Where the target of `text <target>` opens, if it is that: at the `<` that
/// pairs with the last `>`, so the target may have arguments (`Map<K, V>`),
/// or for one with an unpaired sign (`operator<`) at the last after a space.
fn target_start(text: &str) -> Option<usize> {
    let opens = |i: usize| i > 0 && text[..i].ends_with(char::is_whitespace);
    let whole = text.match_indices('<').map(|(i, _)| i).find(|&i| {
        !text[..i].ends_with("operator") && end_of_arguments(&text[i..]) == Some(text.len() - i)
    });
    if let Some(i) = whole {
        return Some(i).filter(|i| opens(*i));
    }
    let text = text.strip_suffix('>')?;
    let mut depth = 1;
    let paired = text.char_indices().rev().find_map(|(i, c)| {
        match c {
            '<' => depth -= 1,
            '>' if !text[..i].ends_with('-') => depth += 1,
            _ => {}
        }
        (depth == 0).then_some(i)
    });
    paired
        .filter(|i| opens(*i))
        .or_else(|| text.rmatch_indices('<').map(|(i, _)| i).find(|i| opens(*i)))
}

/// `text <target>`: the text (if any) and the target.
fn split_title(text: &str) -> (Option<String>, String) {
    let text = text.trim();
    if let Some(i) = target_start(text)
        && let Some(target) = text[i + 1..].strip_suffix('>')
    {
        return (Some(text[..i].trim().to_owned()), target.trim().to_owned());
    }
    (None, text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::split_title;

    #[test]
    fn titled_target_with_arguments() {
        let split = |raw| split_title(raw).1;
        assert_eq!(split("the one <Hook<Rewrite>::run>"), "Hook<Rewrite>::run");
        assert_eq!(split("the one <Map<K, Vec<V>>>"), "Map<K, Vec<V>>");
        assert_eq!(split("a <b> c <d.e>"), "d.e");
        assert_eq!(split("less <operator<>"), "operator<");
        assert_eq!(split("shift <operator>>>"), "operator>>");
        assert_eq!(split("member <operator->>"), "operator->");
        assert_eq!(split("Hook<Rewrite>"), "Hook<Rewrite>");
        assert_eq!(split("Hook<Rewrite>::run"), "Hook<Rewrite>::run");
        assert_eq!(split("a <Less<T>::operator<>"), "Less<T>::operator<");
        assert_eq!(split("a <Vec<T>::operator<=>>"), "Vec<T>::operator<=>");
        for name in [
            "Tr<T, sizeof(T) <= 8>",
            "Sh<1 << 3>",
            "Esc< '<' >",
            "Map< K, V >",
        ] {
            assert_eq!(split_title(name), (None, name.to_owned()));
            let titled = split_title(&format!("a <b> c <{name}>"));
            assert_eq!(titled, (Some("a <b> c".to_owned()), name.to_owned()));
        }
    }
}
