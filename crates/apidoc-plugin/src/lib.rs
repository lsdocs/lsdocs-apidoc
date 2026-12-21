//! The lsdocs side of API documentation, for language packages to build
//! on.
//!
//! A language package implements [`Language`]: it extracts [`Item`]s from
//! source code and says how its signatures look and what its domain's
//! directives and roles are. [`plugin`] turns it into an lsdocs plugin,
//! `apidoc-<domain>`. A package for languages that live together in
//! source (C and C++) implements [`Family`] instead: [`family`] makes one
//! plugin, `apidoc-<name>`, for all of them, with one extraction (each
//! top-level item names its domain), one set of hooks and one index. Each
//! language keeps its own domain, directives, roles and pages; an item
//! may also be another domain's by [`Family::also_in`] (a C++ function
//! with C linkage is `c`'s too). The plugin:
//!
//! - **generates pages** (the hook `generate`): one per module,
//!   under `output` (default `api/<domain>`), each item a section with its
//!   signature and its doc comment, plus an index page listing the
//!   modules. In a plugin of several languages, a domain without items
//!   has no pages, not even an index page. Doc comments are split into sections by
//!   [`lsdocs_apidoc::docstring`] and their text parsed by the project's
//!   parser for the language's doc markup (`host/parse`), so Markdown or
//!   reStructuredText in a docstring becomes real document nodes;
//! - **declares the domain's directives and roles** (syntax extensions),
//!   all from the language's [`Vocabulary`] and nothing else: for each
//!   construct, `.. <domain>:<construct>:: signature` describes one by
//!   hand (`py:class-method`, `cpp:namespace`; its content may hold the
//!   constructs inside it) and `.. <domain>:auto-<construct>:: name`
//!   places a generated item of that construct in a hand-written page; the
//!   scope directive (`current-module`) sets the current scope without
//!   describing anything; `` :<domain>:<role>:`name` `` links to an item,
//!   generated or described by hand (`~name` shows only the last part;
//!   `text <name>` gives the text; an untitled reference to a function,
//!   method or constructor shows `()` after its name if its role takes
//!   one of those, whatever else it takes, so `obj` never does and a
//!   macro never does; one left unresolved shows it if every object type
//!   its role takes is one of those). Aliases behave as the names they
//!   stand for, and a domain alias (`js` for `ts`) writes the same
//!   directives and roles. A scope construct (a module, a namespace) described with
//!   content is the scope of that content only; without content, the
//!   current scope until the next. A page construct (a header) is
//!   documented but qualifies no name;
//! - **resolves references** with an index of every item: names resolve
//!   in the scope they are written in, then as the end of one qualified
//!   name; a role takes the object types its vocabulary says. A reference
//!   this domain lacks tries the fallback domains in order (`cpp` falls
//!   back to `c`), which are domains of the same plugin, on written and
//!   generated pages alike. Item anchors are
//!   `<domain>.<qualified name>`, so `ref` and links by anchor work too.
//!
//! Settings every language package takes (besides its own, e.g. paths):
//!
//! | Option | Default | Meaning |
//! |---|---|---|
//! | `output` | `"api/<domain>"` | Where generated pages go, under the source directory. |
//! | `private` | `false` | Document private items too. |
//! | `title` | `"<Language> API"` | The title of the index page. |
//! | `doc_format` | the language's | The extension of the parser for doc comments (`md`, `rst`). |
//! | `doc_style` | `"auto"` | Docstring sections: `auto`, `plain`, `google`, `numpy`, `sphinx`, `tags`, `headings`. |
//! | `generate` | `true` | Generate pages (off: only the directives and roles). |
//! | `primary` | `false` | Also take the domain's roles without their prefix (`:func:` for `:py:func:`), as Sphinx's `primary_domain` does. In a plugin of several languages, the domain whose roles they are (`"cpp"`). |
//!
//! In a plugin of several languages, `output` and `title` are set per
//! domain, in a table named after it (`[cpp]` with `output = "api/cxx"`);
//! each domain's pages default to `api/<domain>`.
//!
//! Its hooks, referenced as `apidoc-<name>/<id>` (`<name>` is the domain
//! for one language):
//!
//! - `collect` (document, `generate`, priority 300): the items each page describes by
//!   hand (object and module directives), to the collection
//!   `apidoc-<name>-described`. Sent only pages with one of those
//!   directives.
//! - `generate` (project, `generate`): the index of every item and the
//!   generated items, to the collection `apidoc-<name>-index`; a
//!   `link-targets` entry for every item, generated or described by hand
//!   (domain, object type, qualified name, page and anchor), so the
//!   site's resolver (transform-links) and inventories find them; a
//!   `link-roles` entry for every role (the object types it takes and the
//!   domains it searches, in order), so the resolver knows what the
//!   domain's references mean; and the generated pages (`documents`).
//! - `apply` (document, `edit`, priority 300): expands every domain's
//!   directives, then resolves every domain's roles, each in the scopes
//!   its own domain writes, so a doc comment any auto directive placed
//!   has its references resolved. It writes every node kind (`{"node": "*"}`): the auto directives
//!   insert doc comments parsed by the project's parsers. Sent only
//!   pages with one of the domain's directives, a role or an `api-item`.
//!   A role whose target is not in the index becomes a
//!   `pending_reference` (domain, role, target, scope), for the site's
//!   resolver to look up in `link-targets` (inventories of other sites).
//!
//! `collect` and `generate` run in `generate`: they bring in content, so
//! every later hook sees the generated pages. Every language plugin's
//! `collect` (at 300) runs before any `generate` (at 500), so none indexes
//! another's generated pages. `apply` runs in `edit`, so every language
//! plugin's pages exist before any plugin's `apply` (a Python docstring
//! may name a C function); it writes the links, pending references and
//! object targets that transform-links and ext-ref read later in that
//! stage, so it runs early (at 300).

mod domain;
mod family;
mod render;
#[cfg(test)]
mod tests;
mod vocabulary;

use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use family::{Family, Single, family_problems, family_syntax};
pub use lsdocs_apidoc;
use lsdocs_apidoc::index::Entry;
use lsdocs_apidoc::{DocStyle, Index, Item, ItemKind, Param, ParamKind, Signature, Visibility};
use lsdocs_plugin_sdk::doctree::{Document, LinkTarget};
use lsdocs_plugin_sdk::hooks::{
    Collection, DocumentOutput, Hook, InspectDocument, Priority, ProjectOutput, Rewrite,
    RewriteDocument, RunProject,
};
use lsdocs_plugin_sdk::protocol::{
    ArgumentSyntax, ContentSyntax, Defines, Definition, Diagnostic, DirectiveSyntax,
    NodeDefinition, OptionSpec, OptionSyntax, RoleSyntax, Severity, Stage, Syntax,
};
use lsdocs_plugin_sdk::shape::{Inline, NamedShape, Shape as ShapeOf, Shaped, Target};
use lsdocs_plugin_sdk::{Context, Plugin, PluginError, PluginResult, Setup, Shape};
use serde::{Deserialize, Serialize};
use serde_json::Value;
pub use vocabulary::{Alias, AliasOf, Construct, RoleDecl, ScopeKind, Vocabulary, object_type};

/// What a language package provides.
pub trait Language: Send + Sync + 'static {
    /// The domain name, in directives, roles and anchors: `py`, `rs`, `js`,
    /// `cpp`.
    fn domain(&self) -> &str;

    /// The language's name, for titles: `Python`.
    fn name(&self) -> &str;

    /// The language of signature code blocks, for highlighting: `python`.
    fn code_language(&self) -> &str;

    /// The separator of qualified names as the language writes them: `.`
    /// or `::`.
    fn separator(&self) -> &str {
        "."
    }

    /// The extension of the parser for doc comments: `md` or `rst`.
    fn doc_format(&self) -> &str {
        "md"
    }

    /// The docstring convention its comments usually follow: `plain`
    /// unless the language says otherwise.
    fn doc_style(&self) -> DocStyle {
        DocStyle::Plain
    }

    /// The settings the package reads itself (`paths`, ...), besides the
    /// framework's ([`FRAMEWORK_SETTINGS`]); any other key in its
    /// settings file is an error.
    fn settings(&self) -> &[(&str, lsdocs_plugin_sdk::config::Kind)] {
        &[]
    }

    /// Extracts the API: the top-level items (usually modules), the files
    /// read, and problems found. `options` are the plugin's settings, as
    /// its settings file has them; `root` is the project directory, which
    /// relative paths start from.
    fn extract(&self, options: &Value, root: &Path) -> Result<Extracted, String>;

    /// An item's signature, as shown above its documentation.
    fn signature(&self, item: &Item) -> String {
        default_signature(item, self.separator())
    }

    /// The domain's vocabulary: its constructs, roles and aliases, from
    /// which every directive and role is built.
    fn vocabulary(&self) -> Vocabulary;

    /// The item a hand-written description of `construct` stands for:
    /// `signature` is the directive's argument, `scope` the module (or
    /// type) it is in. `None` if the signature makes no sense.
    fn describe(&self, construct: &Construct, signature: &str, scope: &[String]) -> Option<Item> {
        let mut item =
            default_describe(construct.kind.clone(), signature, scope, self.separator())?;
        item.construct = Some(construct.name.clone());
        Some(item)
    }
}

/// What [`Language::extract`] found.
#[derive(Debug, Clone, Default)]
pub struct Extracted {
    /// Top-level items, usually modules.
    pub items: Vec<Item>,
    /// The files read, so the pages are made again when one changes.
    pub files: Vec<String>,
    /// Problems found.
    pub diagnostics: Vec<Diagnostic>,
}

/// The settings every language package takes.
pub const FRAMEWORK_SETTINGS: &[(&str, lsdocs_plugin_sdk::config::Kind)] = {
    use lsdocs_plugin_sdk::config::Kind;
    &[
        ("output", Kind::String),
        ("private", Kind::Bool),
        ("title", Kind::String),
        ("doc_format", Kind::String),
        ("doc_style", Kind::String),
        ("generate", Kind::Bool),
        ("primary", Kind::Bool),
    ]
};

/// The options every language package takes.
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub(crate) struct Options {
    pub output: Option<String>,
    pub private: bool,
    pub title: Option<String>,
    pub doc_format: Option<String>,
    pub doc_style: Option<DocStyle>,
    pub generate: bool,
    /// Read by [`family::primary`]: a flag, or a domain name.
    pub primary: Value,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            output: None,
            private: false,
            title: None,
            doc_format: None,
            doc_style: None,
            generate: true,
            primary: Value::Null,
        }
    }
}

impl Options {
    fn read(value: &Value) -> Result<Self, PluginError> {
        if value.is_null() {
            return Ok(Self::default());
        }
        Self::deserialize(value).map_err(|e| PluginError::new(format!("invalid options: {e}")))
    }
}

/// A value of the plugin's own model carried whole in a collection: its
/// shape is `any`, since only this plugin reads it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Opaque<T>(pub T);

impl<T> Shaped for Opaque<T> {
    fn shape() -> ShapeOf {
        ShapeOf::Named(NamedShape::Any)
    }
}

/// What the plugin knows after generating, for `apply`: the one entry of
/// the collection `apidoc-<name>-index`, written by `generate`.
#[derive(Debug, Default, Serialize, Deserialize, Shape)]
pub(crate) struct State {
    /// Every item, generated or described by hand.
    pub index: Opaque<Index>,
    /// The generated items (top-level, each with its members), for `auto`.
    pub items: Opaque<Vec<Item>>,
}

impl State {
    /// The generated item of `domain` at `path` (the last one, if two
    /// have it).
    pub fn item(&self, domain: &str, path: &[String]) -> Option<&Item> {
        self.items
            .0
            .iter()
            .filter(|top| top.domain.as_deref() == Some(domain))
            .flat_map(Item::walk)
            .rfind(|item| item.path == path)
    }
}

/// An item a page describes by hand: an entry of the collection
/// `apidoc-<name>-described`, written by `collect` for the page (the
/// entry's source).
#[derive(Debug, Clone, Serialize, Deserialize, Shape)]
pub(crate) struct DescribedItem {
    /// The domain whose directive describes it.
    pub domain: String,
    pub path: Vec<String>,
    pub kind: Opaque<ItemKind>,
    pub construct: Option<String>,
}

/// The `link-targets` collection, which the site's resolver
/// (transform-links) reads: `generate` adds every item to it.
pub const LINK_TARGETS: Collection<LinkTargetEntry> = Collection::new("link-targets");

/// An entry of [`LINK_TARGETS`]: something a reference may name. The
/// shape is the one the resolver defines.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Shape)]
pub struct LinkTargetEntry {
    /// The domain: `py`, `rs`, ...
    pub domain: String,
    /// The object type, as inventories name it: `function`, `class`, ...
    pub kind: String,
    /// The qualified name references use, joined with the language's
    /// separator.
    pub name: String,
    /// The page and anchor.
    pub target: Target,
    /// What an untitled reference shows.
    pub title: Option<Inline>,
    /// Among matches, the lowest wins (missing is `0`).
    pub priority: Option<i64>,
}

/// The `link-roles` collection, which the site's resolver
/// (transform-links) reads: what each role takes and where it searches.
pub const LINK_ROLES: Collection<LinkRoleEntry> = Collection::new("link-roles");

/// An entry of [`LINK_ROLES`]: one role of one domain. The shape is the
/// one the resolver defines.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Shape)]
pub struct LinkRoleEntry {
    /// The domain the role is written with: `py`, `js`, ...
    pub domain: String,
    /// The role without its domain: `func`.
    pub role: String,
    /// The object types it takes; empty takes any.
    pub kinds: Vec<String>,
    /// The domains it searches, in order.
    pub domains: Vec<String>,
}

/// The `link-roles` entries of `language`'s vocabulary: every role and
/// role alias, under the domain and under its alias.
pub(crate) fn link_roles(language: &impl Language) -> Vec<LinkRoleEntry> {
    let vocabulary = language.vocabulary();
    let domain = language.domain().to_owned();
    let mut out = Vec::new();
    for prefix in vocabulary.prefixes(&domain) {
        let mut domains = vec![domain.clone()];
        if prefix != domain {
            domains.push(prefix.clone());
        }
        domains.extend(vocabulary.fallback.iter().cloned());
        for (name, role) in vocabulary.role_names() {
            out.push(LinkRoleEntry {
                domain: prefix.clone(),
                role: name,
                kinds: role.takes.clone(),
                domains: domains.clone(),
            });
        }
    }
    out
}

/// The `link-targets` entry of an indexed item.
pub(crate) fn link_target(language: &impl Language, entry: &Entry) -> LinkTargetEntry {
    let name = entry.path.join(language.separator());
    LinkTargetEntry {
        domain: entry.domain.clone(),
        kind: entry.object_type.clone(),
        title: Some(Inline(vec![render::code(&name)])),
        name,
        target: Target(LinkTarget {
            document: Some(entry.page.clone()),
            anchor: Some(entry.anchor.clone()),
            ..LinkTarget::default()
        }),
        priority: None,
    }
}

/// The custom node kinds the plugin inserts that are not its directives'
/// own: hand-placed items (`auto` and object directives) and the kind
/// label in generated headings. Every apidoc plugin inserts them, so each
/// defines them as an override: two language plugins in one project do
/// not clash.
const NODES: &[&str] = &["api-item", "api-kind"];

/// The `collect` hook.
struct Collect<F> {
    family: Arc<F>,
    described: Collection<DescribedItem>,
}

/// The `generate` hook.
struct Generate<F> {
    family: Arc<F>,
    described: Collection<DescribedItem>,
    index: Collection<State>,
}

/// The `apply` hook.
struct Apply<F> {
    family: Arc<F>,
    index: Collection<State>,
}

/// `name` as a `&'static str`, for a collection handle: their names carry
/// the plugin's name, known only when the plugin is made (usually once
/// per process), so this leaks a few bytes each time.
fn leak(name: String) -> &'static str {
    Box::leak(name.into_boxed_str())
}

/// The plugin for `language`, named `apidoc-<domain>`: a family of one.
pub fn plugin<L: Language>(language: L, version: &str) -> Plugin {
    family(Single::new(language), version)
}

/// The plugin for the languages of `family`, named `apidoc-<name>`.
pub fn family<F: Family>(family: F, version: &str) -> Plugin {
    let family = Arc::new(family);
    let name = format!("apidoc-{}", family.name());
    let described = Collection::new(leak(format!("{name}-described")));
    let index = Collection::new(leak(format!("{name}-index")));
    let directives: Vec<String> = family_syntax(&*family, None)
        .directives
        .into_iter()
        .map(|d| d.name)
        .collect();
    let directives: Vec<&str> = directives.iter().map(String::as_str).collect();
    // The directives that describe items: all but the auto directives.
    let describing: Vec<&str> = directives
        .iter()
        .copied()
        .filter(|d| {
            !d.split_once(':')
                .is_some_and(|(_, n)| n.starts_with("auto-"))
        })
        .collect();
    // The roles, with and without the prefix (the unprefixed ones exist
    // only where declared, with `primary`).
    let mut roles: Vec<String> = Vec::new();
    for language in family.languages() {
        let vocabulary = language.vocabulary();
        for prefix in vocabulary.prefixes(language.domain()) {
            roles.push(format!("{prefix}:*"));
        }
        for (role, _) in vocabulary.role_names() {
            if !roles.contains(&role) {
                roles.push(role);
            }
        }
    }
    let for_defines = Arc::clone(&family);
    let for_settings = Arc::clone(&family);
    Plugin::new(name, version)
        .settings({
            let keys = family::settings_keys(&*family);
            move |c| {
                let keys: Vec<(&str, lsdocs_plugin_sdk::config::Kind)> =
                    keys.iter().map(|(k, kind)| (k.as_str(), *kind)).collect();
                let loaded = lsdocs_plugin_sdk::config::settings_toml_keys(c, &keys)?;
                family::check_settings(&*for_settings, &loaded.settings)?;
                Ok(loaded)
            }
        })
        .defines(move |setup: &Setup| {
            let primary = family::primary(&*for_defines, &setup.settings)
                .ok()
                .flatten();
            defines(family_syntax(&*for_defines, primary.as_deref()))
        })
        .hook(
            // In `generate`, with `generate`, so every later hook sees the
            // generated pages. Early in the stage: every language
            // plugin's `collect` runs before any `generate`, so none sees
            // another's generated pages. Sent the pages with an object or
            // module directive: a page without one describes nothing.
            describing
                .iter()
                .fold(
                    Hook::document("collect", Stage::Generate).priority(Priority::EARLY),
                    |h, d| h.reads_directive(d),
                )
                .writes(&described),
            Collect {
                family: Arc::clone(&family),
                described,
            },
        )
        .hook(
            Hook::project("generate", Stage::Generate)
                .reads(&described)
                .writes(&index)
                .writes(&LINK_TARGETS)
                .writes(&LINK_ROLES)
                .writes_documents(),
            Generate {
                family: Arc::clone(&family),
                described,
                index,
            },
        )
        .hook(
            // Sent the pages with one of the domains' directives, a role
            // or a hand-placed item (whose scope its roles resolve in).
            // Writes every node kind: `auto` inserts doc comments parsed by
            // the project's parsers, which may hold any. Early in `edit`,
            // before the hooks that read the links, pending references and
            // object targets it writes.
            roles
                .iter()
                .fold(
                    directives.iter().fold(
                        Hook::document("apply", Stage::Edit).priority(Priority::EARLY),
                        |h, d| h.reads_directive(d),
                    ),
                    |h, r| h.reads_role(r),
                )
                .reads_custom(&["api-item"])
                .reads(&index)
                .writes_all_nodes(),
            Apply { family, index },
        )
        .cacheable()
}

/// What the plugin defines: its domains' directives and roles
/// (`syntax`), and the custom node kinds it inserts ([`NODES`]).
pub(crate) fn defines(syntax: Syntax) -> Defines {
    Defines {
        nodes: NODES
            .iter()
            .map(|kind| NodeDefinition {
                name: format!("custom:{kind}"),
                is_override: true,
            })
            .collect(),
        directives: syntax
            .directives
            .into_iter()
            .map(|syntax| Definition {
                syntax,
                is_override: false,
            })
            .collect(),
        roles: syntax
            .roles
            .into_iter()
            .map(|syntax| Definition {
                syntax,
                is_override: false,
            })
            .collect(),
    }
}

/// The directives and roles of `language`'s domain, with descriptions
/// for editors' completion menus and hovers.
pub(crate) fn syntax(language: &impl Language, primary: bool) -> Syntax {
    let d = language.domain();
    let lang = language.name();
    let options = |items: &[(&str, OptionSyntax, &str)]| {
        items
            .iter()
            .map(|(name, kind, description)| {
                (
                    (*name).to_owned(),
                    OptionSpec {
                        kind: *kind,
                        description: Some((*description).to_owned()),
                    },
                )
            })
            .collect()
    };
    let vocabulary = language.vocabulary();
    let mut directives: Vec<(String, DirectiveSyntax)> = Vec::new();
    for construct in &vocabulary.constructs {
        let what = format!(
            "{} {lang} {}",
            article(lang),
            construct.name.replace('-', " ")
        );
        let description = match construct.scope {
            ScopeKind::Names => format!(
                "Describes {what}; without content, it is the current scope until the next.\n\n\
                 Argument: its name."
            ),
            ScopeKind::Page => format!("Describes {what}.\n\nArgument: its name."),
            ScopeKind::None => format!("Describes {what} by hand.\n\nArgument: its signature."),
        };
        directives.push((
            construct.name.clone(),
            DirectiveSyntax {
                description: Some(description),
                required_arguments: 1,
                final_argument_whitespace: true,
                options: options(&[
                    (
                        "noindex",
                        OptionSyntax::Flag,
                        "Makes no index entry or link target for it.",
                    ),
                    (
                        "module",
                        OptionSyntax::Required,
                        "The module it is in, instead of the current one.",
                    ),
                ]),
                content: ContentSyntax::Blocks,
                ..DirectiveSyntax::default()
            },
        ));
        if construct.auto {
            directives.push((
                format!("auto-{}", construct.name),
                DirectiveSyntax {
                    description: Some(format!(
                        "Inserts the generated documentation of {what}.\n\nArgument: its name."
                    )),
                    required_arguments: 1,
                    options: options(&[(
                        "no-members",
                        OptionSyntax::Flag,
                        "Leaves out the item's members.",
                    )]),
                    argument: ArgumentSyntax::Text,
                    ..DirectiveSyntax::default()
                },
            ));
        }
    }
    if let Some(scope) = &vocabulary.scope_directive {
        directives.push((
            scope.clone(),
            DirectiveSyntax {
                description: Some(format!(
                    "Makes {} {lang} scope the current one, without describing it.\n\n\
                     Argument: its qualified name.",
                    article(lang)
                )),
                required_arguments: 1,
                ..DirectiveSyntax::default()
            },
        ));
    }
    for alias in vocabulary
        .aliases
        .iter()
        .filter(|a| a.of == AliasOf::Directive)
    {
        if let Some((_, canonical)) = directives.iter().find(|(n, _)| *n == alias.canonical) {
            let mut syntax = canonical.clone();
            syntax.description = Some(format!("Alias of `{d}:{}`.", alias.canonical));
            directives.push((alias.name.clone(), syntax));
        }
    }
    let role_description = |role: &RoleDecl| {
        let what = match role.takes.split_last() {
            None => format!("any documented {lang} object"),
            Some((last, [])) => format!("{} {lang} {last}", article(lang)),
            Some((last, rest)) => format!("{} {lang} {} or {last}", article(lang), rest.join(", ")),
        };
        format!("Links to {what}.")
    };
    let mut roles: Vec<(String, String)> = Vec::new();
    for (name, role) in vocabulary.role_names() {
        let mut description = role_description(role);
        if name != role.name {
            description = format!("{description} Alias of `{d}:{}`.", role.name);
        }
        roles.push((name, description));
    }
    let mut syntax = Syntax {
        directives: Vec::new(),
        roles: Vec::new(),
    };
    for prefix in vocabulary.prefixes(d) {
        for (name, directive) in &directives {
            let mut directive = directive.clone();
            directive.name = format!("{prefix}:{name}");
            syntax.directives.push(directive);
        }
        for (name, description) in &roles {
            syntax.roles.push(RoleSyntax {
                name: format!("{prefix}:{name}"),
                description: Some(format!("{description}\n\nContent: its name.")),
            });
        }
    }
    if primary {
        for (name, description) in &roles {
            syntax.roles.push(RoleSyntax {
                name: name.clone(),
                description: Some(format!(
                    "{description} Short for `{d}:{name}`.\n\nContent: its name."
                )),
            });
        }
    }
    syntax
}

/// The indefinite article before `word`: `an` before a vowel, else `a`.
pub(crate) fn article(word: &str) -> &'static str {
    match word.chars().next().map(|c| c.to_ascii_lowercase()) {
        Some('a' | 'e' | 'i' | 'o' | 'u') => "an",
        _ => "a",
    }
}

/// A warning about API documentation.
pub(crate) fn warning(
    span: Option<lsdocs_plugin_sdk::doctree::Span>,
    message: impl Into<String>,
) -> Diagnostic {
    Diagnostic {
        severity: Severity::Warning,
        message: message.into(),
        span,
        code: Some("apidoc".into()),
        ..Diagnostic::default()
    }
}

/// Where generated pages go, under the source directory.
pub(crate) fn output(language: &impl Language, options: &Options) -> String {
    options
        .output
        .clone()
        .unwrap_or_else(|| format!("api/{}", language.domain()))
        .trim_matches('/')
        .to_owned()
}

/// The family's language of `domain`.
fn language_of<'a, F: Family>(family: &'a F, domain: &str) -> Option<&'a F::Language> {
    family.languages().iter().find(|l| l.domain() == domain)
}

/// The plugin's options, `primary` checked.
fn read_options<F: Family>(
    family: &F,
    settings: &Value,
) -> PluginResult<(Options, Option<String>)> {
    let options = Options::read(settings)?;
    let primary = family::primary(family, settings).map_err(PluginError::new)?;
    Ok((options, primary))
}

/// The options of `language`'s domain.
fn domain_options(
    options: &Options,
    settings: &Value,
    language: &impl Language,
) -> PluginResult<Options> {
    family::for_domain(options, settings, language.domain()).map_err(PluginError::new)
}

impl<F: Family> InspectDocument for Collect<F> {
    async fn run(
        &self,
        doc: &Document,
        out: &mut DocumentOutput,
        ctx: &Context,
    ) -> PluginResult<()> {
        read_options(&*self.family, ctx.settings())?;
        for language in self.family.languages() {
            for (path, kind, construct) in domain::described(language, doc) {
                out.add(
                    &self.described,
                    DescribedItem {
                        domain: language.domain().to_owned(),
                        path,
                        kind: Opaque(kind),
                        construct,
                    },
                )?;
            }
        }
        Ok(())
    }
}

impl<F: Family> RunProject for Generate<F> {
    async fn run(&self, out: &mut ProjectOutput, ctx: &Context) -> PluginResult<()> {
        let family = &*self.family;
        let (options, primary) = read_options(family, ctx.settings())?;
        let languages = family.languages();
        let vocabularies: Vec<Vocabulary> = languages.iter().map(|l| l.vocabulary()).collect();
        let object_type = |domain: &str, kind: &ItemKind, construct: Option<&str>| {
            let i = languages
                .iter()
                .position(|l| l.domain() == domain)
                .unwrap_or(0);
            vocabularies[i].object_type(domain, kind, construct)
        };
        let mut state = State::default();
        // Items described by hand, where they are.
        for entry in ctx.entries(&self.described)?.iter() {
            let item = &entry.value;
            state.index.0.add(Entry {
                domain: item.domain.clone(),
                anchor: lsdocs_apidoc::anchor(&item.domain, &item.path),
                path: item.path.clone(),
                object_type: object_type(&item.domain, &item.kind.0, item.construct.as_deref()),
                kind: item.kind.0.clone(),
                page: entry.source.clone().unwrap_or_default(),
            });
        }
        if options.generate {
            let root = ctx
                .project()
                .root
                .clone()
                .map(PathBuf::from)
                .unwrap_or_default();
            let names: Vec<&str> = languages.iter().map(|l| l.name()).collect();
            let extracted = family
                .extract(ctx.settings(), &root)
                .map_err(|e| PluginError::new(format!("{}: {e}", names.join("/"))))?;
            for diagnostic in extracted.diagnostics {
                out.diagnostic(diagnostic);
            }
            for file in extracted.files {
                out.depends_on(file);
            }
            let mut items = extracted.items;
            let first = languages.first().map(|l| l.domain().to_owned());
            let domains = family::domains(family);
            for item in &mut items {
                if item.domain.is_none() {
                    item.domain.clone_from(&first);
                }
                if let Some(domain) = &item.domain
                    && !domains.contains(&domain.as_str())
                {
                    out.diagnostic(warning(
                        None,
                        format!(
                            "{}: its domain `{domain}` is not one of this plugin's ({}); not documented",
                            item.path.join("."),
                            domains
                                .iter()
                                .map(|d| format!("`{d}`"))
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                    ));
                }
            }
            if !options.private {
                items.retain(|i| i.visibility == Visibility::Public);
                for item in &mut items {
                    item.retain(&|i| i.visibility == Visibility::Public);
                }
            }
            // Every domain's items are indexed before any page renders, so
            // a page's references reach the fallback domains.
            let mut per_domain = Vec::new();
            for language in languages {
                let domain = language.domain();
                let options = domain_options(&options, ctx.settings(), language)?;
                let mine: Vec<Item> = items
                    .iter()
                    .filter(|i| i.domain.as_deref() == Some(domain))
                    .cloned()
                    .collect();
                let output = output(language, &options);
                let pages = render::pages(&mine, &output);
                // In a family of several, a domain without items has no
                // pages (no empty index page); one language keeps its own.
                if languages.len() > 1 && pages.placed.is_empty() {
                    continue;
                }
                for (page, item) in &pages.placed {
                    let anchor = lsdocs_apidoc::anchor(domain, &item.path);
                    // Also another domain's, by its name there (C linkage),
                    // at the same place.
                    for (other, path) in family.also_in(item) {
                        state.index.0.add(Entry {
                            object_type: object_type(&other, &item.kind, item.construct.as_deref()),
                            domain: other,
                            path,
                            kind: item.kind.clone(),
                            page: page.clone(),
                            anchor: anchor.clone(),
                        });
                    }
                    state.index.0.add(Entry {
                        domain: domain.to_owned(),
                        path: item.path.clone(),
                        object_type: object_type(domain, &item.kind, item.construct.as_deref()),
                        kind: item.kind.clone(),
                        page: page.clone(),
                        anchor,
                    });
                }
                per_domain.push((language, options, mine, output));
            }
            for (language, options, mine, output) in per_domain {
                let renderer = render::Renderer::new(language, &options, ctx)
                    .bare(primary.as_deref() == Some(language.domain()));
                for document in renderer.documents(&mine, &output, &state.index.0).await {
                    out.document(document);
                }
                for diagnostic in renderer.take_diagnostics() {
                    out.diagnostic(diagnostic);
                }
            }
            state.items = Opaque(items);
        }
        for entry in state.index.0.entries() {
            if let Some(language) = language_of(family, &entry.domain) {
                out.add(&LINK_TARGETS, link_target(language, entry))?;
            }
        }
        for language in languages {
            for entry in link_roles(language) {
                out.add(&LINK_ROLES, entry)?;
            }
        }
        out.add(&self.index, state)
    }
}

impl<F: Family> RewriteDocument for Apply<F> {
    async fn run(
        &self,
        document: &mut Document,
        out: &mut DocumentOutput<Rewrite>,
        ctx: &Context,
    ) -> PluginResult<()> {
        let family = &*self.family;
        let (options, primary) = read_options(family, ctx.settings())?;
        let entries = ctx.entries(&self.index)?;
        let empty = State::default();
        let state = entries.first().map_or(&empty, |e| &e.value);
        let mut diagnostics = Vec::new();
        // Every domain's directives first, so the doc comments any auto
        // directive places are there; then every domain's references,
        // each in its own scopes.
        for language in family.languages() {
            let options = domain_options(&options, ctx.settings(), language)?;
            let bare = primary.as_deref() == Some(language.domain());
            let renderer = render::Renderer::new(language, &options, ctx).bare(bare);
            domain::expand_page(language, state, &renderer, document, &mut diagnostics).await;
        }
        for language in family.languages() {
            let bare = primary.as_deref() == Some(language.domain());
            let fallback = language.vocabulary().fallback;
            let lookup = domain::Lookup::new(&state.index.0, &fallback).bare(bare);
            domain::resolve_page(language, &lookup, document, &mut diagnostics);
        }
        domain::strip_scope_markers(&mut document.children);
        for diagnostic in diagnostics {
            out.diagnostic(diagnostic);
        }
        Ok(())
    }
}

/// A signature in a generic notation: `async name<T>(a: int = 1, *rest) ->
/// str` for callables, `class Name<T>(Base)` for types, `name: type =
/// value` for fields and constants.
pub fn default_signature(item: &Item, separator: &str) -> String {
    if let Some(text) = item.signature.as_ref().and_then(|s| s.text.clone()) {
        return text;
    }
    let name = item.name();
    let generics = item
        .signature
        .as_ref()
        .filter(|s| !s.generics.is_empty())
        .map(|s| format!("<{}>", s.generics.join(", ")))
        .unwrap_or_default();
    let typed = |ty: &Option<String>, value: &Option<String>| {
        let mut out = name.to_owned();
        if let Some(ty) = ty {
            out.push_str(": ");
            out.push_str(ty);
        }
        if let Some(value) = value {
            out.push_str(" = ");
            out.push_str(value);
        }
        out
    };
    match &item.kind {
        kind if kind.is_module() => format!("{} {}", kind.label(), item.qualified(separator)),
        kind if kind.is_callable() => {
            let sig = item.signature.clone().unwrap_or_default();
            let mut out = String::new();
            for modifier in &sig.modifiers {
                out.push_str(modifier);
                out.push(' ');
            }
            out.push_str(name);
            out.push_str(&generics);
            out.push('(');
            let params: Vec<String> = sig.params.iter().map(param).collect();
            out.push_str(&params.join(", "));
            out.push(')');
            if let Some(returns) = &sig.returns {
                out.push_str(" -> ");
                out.push_str(returns);
            }
            out
        }
        ItemKind::TypeAlias => match &item.ty {
            Some(ty) => format!("type {name}{generics} = {ty}"),
            None => format!("type {name}{generics}"),
        },
        kind if kind.is_type() => {
            let mut out = format!("{} {name}{generics}", kind.label());
            if !item.bases.is_empty() {
                out.push_str(&format!("({})", item.bases.join(", ")));
            }
            out
        }
        _ => typed(&item.ty, &item.value),
    }
}

fn param(p: &Param) -> String {
    let prefix = match p.kind {
        ParamKind::Variadic => "*",
        ParamKind::KeywordVariadic => "**",
        _ => "",
    };
    let mut out = format!("{prefix}{}", p.name);
    if let Some(ty) = &p.ty {
        out.push_str(": ");
        out.push_str(ty);
    }
    if let Some(default) = &p.default {
        out.push_str(" = ");
        out.push_str(default);
    }
    out
}

/// Reads a signature in the generic notation [`default_signature`]
/// writes: `name(a: int = 1, *rest) -> str`, or for other kinds `name`,
/// `name: type = value`, `name(Base)`.
pub fn default_describe(
    kind: ItemKind,
    signature: &str,
    scope: &[String],
    separator: &str,
) -> Option<Item> {
    let signature = signature.trim();
    // The name ends at what follows it; `::` is part of it.
    let bytes = signature.as_bytes();
    let mut name_end = signature.len();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b':' if bytes.get(i + 1) == Some(&b':') => i += 2,
            b'(' | b'<' | b':' | b'=' | b' ' => {
                name_end = i;
                break;
            }
            _ => i += 1,
        }
    }
    let qualified = &signature[..name_end];
    if qualified.is_empty() {
        return None;
    }
    let mut path = scope.to_vec();
    path.extend(
        qualified
            .split(separator)
            .flat_map(|p| p.split('.'))
            .filter(|p| !p.is_empty())
            .map(str::to_owned),
    );
    let mut item = Item::new(kind.clone(), path);
    let rest = signature[name_end..].trim();
    let (generics, rest) = match rest.strip_prefix('<') {
        Some(after) => match matching(after, '<', '>') {
            Some(end) => (split_top(&after[..end]), after[end + 1..].trim()),
            None => (Vec::new(), rest),
        },
        None => (Vec::new(), rest),
    };
    if let Some(after) = rest.strip_prefix('(') {
        let end = matching(after, '(', ')')?;
        let inside = &after[..end];
        let tail = after[end + 1..].trim();
        if kind.is_callable() {
            let params = split_top(inside)
                .into_iter()
                .filter(|p| !p.is_empty() && p != "/" && p != "*")
                .map(|p| parse_param(&p))
                .collect();
            let returns = tail
                .strip_prefix("->")
                .or_else(|| tail.strip_prefix(':'))
                .map(|r| r.trim().to_owned())
                .filter(|r| !r.is_empty());
            item.signature = Some(Signature {
                generics,
                params,
                returns,
                ..Signature::default()
            });
        } else {
            item.bases = split_top(inside)
                .into_iter()
                .filter(|b| !b.is_empty())
                .collect();
            if !generics.is_empty() {
                item.signature = Some(Signature {
                    generics,
                    ..Signature::default()
                });
            }
        }
    } else {
        if !generics.is_empty() {
            item.signature = Some(Signature {
                generics,
                ..Signature::default()
            });
        }
        let (ty, value) = match rest.split_once('=') {
            Some((ty, value)) => (ty, Some(value.trim().to_owned())),
            None => (rest, None),
        };
        let ty = ty.trim().trim_start_matches(':').trim();
        item.ty = (!ty.is_empty()).then(|| ty.to_owned());
        item.value = value.filter(|v| !v.is_empty());
        if kind.is_callable() {
            item.signature.get_or_insert_with(Signature::default);
        }
    }
    Some(item)
}

/// `name: type = default`, with `*` and `**` for variadics.
fn parse_param(text: &str) -> Param {
    let text = text.trim();
    let (kind, text) = if let Some(rest) = text.strip_prefix("**") {
        (ParamKind::KeywordVariadic, rest)
    } else if let Some(rest) = text.strip_prefix('*') {
        (ParamKind::Variadic, rest)
    } else if let Some(rest) = text.strip_prefix("...") {
        (ParamKind::Variadic, rest)
    } else {
        (ParamKind::Normal, text)
    };
    let (head, default) = match text.split_once('=') {
        Some((head, default)) => (head, Some(default.trim().to_owned())),
        None => (text, None),
    };
    let (name, ty) = match head.split_once(':') {
        Some((name, ty)) => (name.trim(), Some(ty.trim().to_owned())),
        None => (head.trim(), None),
    };
    let kind = if matches!(name, "self" | "this" | "&self" | "&mut self" | "cls") {
        ParamKind::Receiver
    } else {
        kind
    };
    Param {
        name: name.to_owned(),
        ty: ty.filter(|t| !t.is_empty()),
        default,
        kind,
    }
}

/// The index in `text` of the bracket closing an `open` already passed.
fn matching(text: &str, open: char, close: char) -> Option<usize> {
    let mut depth = 0usize;
    for (i, c) in text.char_indices() {
        if c == open {
            depth += 1;
        } else if c == close {
            if depth == 0 {
                return Some(i);
            }
            depth -= 1;
        }
    }
    None
}

/// `text` split at commas outside brackets and quotes, each part trimmed.
fn split_top(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut current = String::new();
    let mut previous = ' ';
    for c in text.chars() {
        let arrow = c == '>' && previous == '-';
        previous = c;
        match (quote, c) {
            (None, '>') if arrow => {}
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(' | '[' | '{' | '<') => depth += 1,
            (None, ')' | ']' | '}' | '>') => depth -= 1,
            (None, ',') if depth == 0 => {
                parts.push(current.trim().to_owned());
                current.clear();
                continue;
            }
            _ => {}
        }
        current.push(c);
    }
    if !current.trim().is_empty() {
        parts.push(current.trim().to_owned());
    }
    parts
}

/// The target an item of `object_type` at `path` is linked to: its
/// anchor, as an object of the language's domain (for inventories).
fn object_target(
    language: &impl Language,
    object_type: &str,
    path: &[String],
    span: Option<lsdocs_plugin_sdk::doctree::Span>,
) -> lsdocs_plugin_sdk::doctree::Node {
    lsdocs_plugin_sdk::doctree::ObjectTarget {
        span,
        id: lsdocs_apidoc::anchor(language.domain(), path),
        domain: language.domain().to_owned(),
        kind: object_type.to_owned(),
        name: path.join(language.separator()),
        display: None,
    }
    .into()
}
