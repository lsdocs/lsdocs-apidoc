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
//! - **extracts the items** and serves them to the pages that place them:
//!   `.. <domain>:auto-<construct>:: name` shows an item's signature and
//!   doc comment (and its members, unless `:no-members:`). Doc comments
//!   are split into sections by [`lsdocs_apidoc::docstring`] and their
//!   text parsed by the project's parser for the doc markup
//!   (`host/parse`), so Markdown or reStructuredText in a docstring
//!   becomes real document nodes. A member the item's own doc comment
//!   places is shown there, and not again in the list of members.
//!   `:with-summary:` puts tables of the direct members before them, one
//!   for each kind, each with a link and the first paragraph of its doc
//!   comment; with `:no-members:`, only those. `:dialect-preset: name`
//!   reads the doc comments shown in that `doc_style`, whatever the
//!   settings say, and in the markup that style is written in: `sphinx`
//!   in reStructuredText, `doxygen` and `jsdoc` in Markdown, the others in
//!   the one set. The directives in those doc comments take it on, unless
//!   they set their own. What is read before any directive, the groups
//!   tags name and `\copydoc`, goes by the settings;
//! - **generates pages** if the setting `pages` has a `root`: an index
//!   there, a page for each module (`<root>/<its path>/index`), and with
//!   `split` for the types in it (`class`) or everything in it (`item`).
//!   An item in no module is on a page for its header, below what the
//!   header's own doc comment says. A family of several
//!   languages has a directory for each domain. A page is made from a Jinja
//!   template, built in (in the `markup` `md` or `rst`) or the project's,
//!   and read by the project's parser, so it holds what an author could
//!   write: the template places items with the auto directives
//!   (`auto(item)`). The project's templates are in the directory
//!   `templates`, by what a page is about, the finest name first:
//!   `py/constant.md.jinja`, `constant.md.jinja`, `variable.md.jinja`,
//!   `item.md.jinja`. A page lists those below it in `nav_children`, for
//!   navigation that follows toctrees. A file the author wrote at a page's
//!   path takes its place, and an item placed on a written page is linked to
//!   there. Items that fit `exclude` have no page, nor has what is below
//!   them; a header's namespaces do, since other headers open them;
//! - **groups items**: `.. <domain>:auto-group:: name` places every item
//!   of the domain in a group, in the order they were extracted, and in a
//!   doc comment those among the members of its item. A doc comment tags
//!   its item with `:group: name` (`@group name` or `@ingroup a b` in the
//!   styles `doxygen` and `jsdoc`), an overloaded one in any overload's
//!   comment, and the setting `groups` gives items without a tag theirs. The
//!   title and text a doc comment gives a group ([`GroupDocs`]) come before
//!   its items (or stand alone, if it has a text and no items), unless the directive has `:no-text:`;
//! - **declares the domain's directives and roles** (syntax extensions),
//!   all from the language's [`Vocabulary`] and nothing else: for each
//!   construct, `.. <domain>:<construct>:: signature` describes one by
//!   hand (`py:class-method`, `cpp:namespace`; its content may hold the
//!   constructs inside it, which may repeat its name: `File.read` in
//!   `File` is `read` there) and `.. <domain>:auto-<construct>:: name`
//!   places an extracted item of that construct in a page; the
//!   scope directive (`current-module`) sets the current scope without
//!   describing anything; `` :<domain>:<role>:`name` `` links to an item,
//!   placed or described by hand (`~name` shows only the last part;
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
//! - **resolves references** with an index of the items pages describe or
//!   place (an item no page shows is no link target): names resolve in
//!   the scope they are written in, then as the end of one qualified
//!   name; a role takes the object types its vocabulary says. A reference
//!   this domain lacks tries the fallback domains in order (`cpp` falls
//!   back to `c`), which are domains of the same plugin, in pages and
//!   placed doc comments alike. There a role also takes a type of a kind it
//!   takes, if its object type has another name. A name that says what kind it
//!   is of ([`Language::kinds_in_name`]) has no target if only an item of
//!   another kind has that name; if it may be of several, a role that takes
//!   the likeliest takes them all. Item anchors are
//!   `<domain>.<qualified name>` (of items of one name, all but one with
//!   their construct after it: `py.geo.solve-function` beside the module),
//!   so `ref` and links by anchor work too;
//! - **knows re-exports as names** of their items, for a language that says
//!   so ([`Language::reexports_are_names`]): directives, roles, groups and
//!   doc comments take an item by any name it is exported as, and all lead
//!   to the one place it is documented in, under the name it has where it
//!   is defined. A module that lists a re-export shows a link to that
//!   place, or the item itself if nothing else places it. An extractor
//!   finds the re-exports with [`reexports::resolve`], which also gives
//!   what a module that is not documented defines (`_impl`) the public name
//!   it is exported as.
//!
//! Settings every language package takes (besides its own, e.g. paths):
//!
//! | Option | Default | Meaning |
//! |---|---|---|
//! | `private` | `false` | Document private items too. |
//! | `doc_format` | the language's | The extension of the parser for doc comments (`md`, `rst`). |
//! | `doc_style` | the language's | Docstring sections: `plain`, `google`, `numpy`, `sphinx`, `doxygen`, `jsdoc` (TSDoc too). |
//! | `primary` | `false` | Also take the domain's roles without their prefix (`:func:` for `:py:func:`), as Sphinx's `primary_domain` does. In a plugin of several languages, the domain whose roles they are (`"cpp"`). |
//! | `groups` | none | Patterns of the names in each group, for items without a group tag: `groups = { helpers = ["shapes.to_*"] }`. `*` stands for any characters within one part of a name, `**` across parts. |
//! | `auto_directive_defaults` | none | Defaults for options of the auto directives, below. |
//! | `image_root` | none | The directory of the images doc comments name by a relative path: absolute, or relative to the project. Without it, they are relative to the page. |
//!
//! `auto_directive_defaults` gives options of the auto directives another
//! default, for every domain of the plugin or for one, whose own come
//! first:
//!
//! ```toml
//! [auto_directive_defaults]
//! with-summary = true
//!
//! [auto_directive_defaults.cpp]
//! dialect-preset = "doxygen"
//! ```
//!
//! It takes `no-members`, `with-summary`, `dialect-preset`, and `no-text` for
//! `auto-group`. A directive deviates with `:with-members:`, `:no-summary:`,
//! `:with-text:` or a preset of its own.
//! The default preset is a setting like `doc_style`, which it comes before:
//! the group tags and `\copydoc` go by it too, and an entry for a path with
//! a `doc_style` of its own does not take it.
//!
//! An image in a doc comment may be an absolute path too, whatever
//! `image_root` says. One that is not in the docs' source directory is
//! copied to `_images/<domain>/` in the output, and named to the link
//! checker in the collection `static-files`. This is for the images the
//! parser reads: not those of raw HTML, nor of a directive's content that
//! it leaves unparsed.
//!
//! `doc_format` and `doc_style` may also be set per path, on a table entry
//! of the package's entries setting ([`Language::entries_option`], such as
//! `paths = [{ path = "src/legacy", doc_style = "numpy" }]`): a doc comment
//! takes each from the longest entry path holding its file, else the
//! default preset, else the plugin-wide setting, else the language's
//! default.
//!
//! The styles `doxygen` and `jsdoc` are dialects: beside the section tags
//! read here, their comments have markup of their own (`\c word`,
//! `{@code text}`), which the parser is asked to read by the fragment's
//! `dialect_preset`. parser-myst does; another parser reads its plain
//! markup. In `doxygen`, a tag's text ends at a blank line and an unknown
//! tag is text; in `jsdoc`, it ends at the next tag, and an unknown tag
//! titles a section. A `jsdoc` example without a code fence is code.
//!
//! The types in a signature are links to where they are documented, in the
//! block's `children` ([`Language::signature_links`]). One the plugin does
//! not document is a `pending_reference` that is `optional`: another plugin
//! may know it, and nothing is reported if none does.
//!
//! An item on a page, placed or described by hand, is a `custom` node that
//! says what its parts are, for any renderer:
//!
//! - `api-item`: the item. It holds its `object_target`, if links go to
//!   this showing, then one or more `api-signature`, each followed by an
//!   `api-body` if there is anything below it. Its attributes are `name`
//!   (the qualified name, as the language writes it: `geo::Point`), `scope`
//!   (the same as a list), `item_kind`, `domain` and, with an
//!   `object_target`, `toc`.
//! - `api-signature`: one `code_block`, of one signature or of several that
//!   share the documentation below. `names` has the byte ranges (`[start,
//!   end]`, the end not included) of the item's own name in the code, for
//!   each signature it was found in
//!   ([`Language::signature_names`]); it is missing if there is none.
//! - `api-body`: the documentation, and in the last one what a re-export is
//!   of, the summary and the members, each an `api-item`.
//! - `api-field`: a titled part of the documentation, its title first.
//!   `name` is `parameters`, `type-parameters`, `returns`, `return-values`,
//!   `yields`, `raises`, `attributes`, `examples`, `see-also`, or `section`
//!   for one with a title of its own.
//!
//! `toc` asks for the item to be listed in the page's table of contents
//! (by transform-toc): `title` is its name in the item it is shown in,
//! `name` its full name and `kind` what it is.
//!
//! The extraction runs in the background: the first hook of a session
//! (`pages`, `collect`, or `generate` if no page has a directive) starts
//! [`Family::extract`] on a blocking thread, and the hooks wait for it.
//! It is kept for the session, and `generate` extracts again when a file
//! it read has changed. The plugin caches it in its stash
//! (`extract.msgpack`), keyed by the plugin's version, its settings but
//! for `pages`, and [`Family::cache_key`], with a digest of every file read: the next
//! session loads it while all of those are the same. An extractor
//! reports progress through [`Run::progress`] (the host logs it at debug)
//! and stops once [`Run::cancelled`]: `shutdown` cancels it, and nothing
//! a cancelled extraction returns is kept.
//!
//! Its hooks, referenced as `apidoc-<name>/<id>` (`<name>` is the domain
//! for one language):
//!
//! - `pages` (project, `generate`, priority 500): the generated pages. It
//!   depends on the files extracted from, the templates, and the files that
//!   would take a page's place, those not there included.
//! - `collect` (document, `generate`, priority 700): the items each page
//!   describes by hand (object and module directives), to the collection
//!   `apidoc-<name>-described`, and those its auto directives place, with
//!   the scope each is written in, to `apidoc-<name>-placed`. Sent only
//!   pages with one of the domains' directives.
//! - `generate` (project, `generate`, priority 800): the extracted items and the index
//!   of the items pages describe or place, to the collection
//!   `apidoc-<name>-index`. An item may be shown many times, and links to
//!   it go to one of them: the first place showing it by a name (its own,
//!   or that of an item it is a member of), else by a group, the pages
//!   then in order of their source paths; among either, written pages come
//!   before generated ones. The other showings have no
//!   anchors. Naming an item that is already named is a warning, unless
//!   one of the pages is generated; showing it by a group never is. A `link-targets` entry
//!   for every indexed item (domain, object type, qualified name, page
//!   and anchor), so the site's resolver (transform-links) and
//!   inventories find them; a `link-roles` entry for every role (the
//!   object types it takes and the domains it searches, in order), so the
//!   resolver knows what the domain's references mean.
//! - `place` (document, `draft`): expands every domain's directives: the
//!   object directives, and the auto directives, whose items' doc comments
//!   it inserts as `generate` parsed them. It writes every node kind
//!   (`{"node": "*"}`), as doc comments hold any. Sent only pages with one
//!   of the domains' directives.
//! - `apply` (document, `edit`, priority 300): resolves every domain's
//!   roles, each in the scopes its own domain writes. Sent only pages with
//!   a role, an `api-item`, an `api-scope` (the marker of a scope, which it
//!   removes) or an `api-mention` (a name in a doc comment that becomes a
//!   link if an item has it, and text if not). A role whose target is not in the index becomes a
//!   `pending_reference` (domain, role, target, scope), for the site's
//!   resolver to look up in `link-targets` (inventories of other sites).
//!
//! `pages`, `collect` and `generate` run in `generate`, in that order. `place` runs in `draft` (at 500), so every plugin
//! reads a doc comment as if it were written on the page: a hook that
//! expands or collects what pages hold runs after it, in `draft` at a
//! higher priority or in a later stage. `apply` runs in `edit`, early (at
//! 300): it writes the links and pending references that transform-links
//! and ext-ref read later in that stage.

mod anchors;
mod copies;
mod defaults;
mod domain;
mod extraction;
mod family;
mod groups;
mod images;
mod items;
mod names;
mod own_name;
mod pages;
mod parts;
mod prepare;
pub mod reexports;
mod render;
mod showing;
mod stash_cache;
mod summary;
mod syntax;
#[cfg(test)]
mod tests;
mod vocabulary;

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use extraction::Extractor;
pub use extraction::Run;
pub use family::{Family, Single, family_problems, family_syntax};
pub use groups::GroupDocs;
pub use lsdocs_apidoc;
use lsdocs_apidoc::index::{Entry, Resolved};
use lsdocs_apidoc::{
    DocStyle, Index, Item, ItemKind, Param, ParamKind, Pattern, Signature, SignatureLink,
};
use lsdocs_plugin_sdk::doctree::{CodeBlock, Document, LinkTarget, Node};
use lsdocs_plugin_sdk::hooks::{
    Collection, DocumentOutput, Hook, InspectDocument, Kind, Priority, ProjectOutput, Rewrite,
    RewriteDocument, RunProject,
};
use lsdocs_plugin_sdk::protocol::{
    ArgumentSyntax, ContentSyntax, Defines, Definition, Diagnostic, DirectiveSyntax, FileContent,
    FileEntry, NodeDefinition, OptionSpec, OptionSyntax, RoleSyntax, Severity, Stage, Syntax,
};
use lsdocs_plugin_sdk::shape::{Inline, NamedShape, OutputPath, Shape as ShapeOf, Shaped, Target};
use lsdocs_plugin_sdk::{Context, FILES, Plugin, PluginError, PluginResult, Setup, Shape};
pub use own_name::OwnName;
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

    /// `name` with the separators its path is found by (`.` or `::`),
    /// where the language also writes others: Lua's method `Square:scale`
    /// is `Square.scale`. It is given the names that pages, doc comments
    /// and settings write, patterns included, and in a signature the name
    /// of what can be called. As it is by default.
    fn read_name<'n>(&self, name: &'n str) -> Cow<'n, str> {
        Cow::Borrowed(name)
    }

    /// The kinds of what `name` may name, where the way it is written says
    /// so, the likeliest first: Objective-C's `-[Shape count]` is a method,
    /// or else a property. Only items of these are then found by it, one of
    /// an earlier kind before others, or fit it as a pattern. A role that
    /// takes the last construct of the first kind takes the others too. It is given the
    /// names [`Language::read_name`] is. Empty, as by default, is any kind.
    fn kinds_in_name(&self, _name: &str) -> Vec<ItemKind> {
        Vec::new()
    }

    /// Whether a link to a function, method or constructor of the
    /// language, of `kind` and at `path`, shows `()` after its name. For a
    /// target that is not found, it is asked of each kind the role takes.
    /// It does by default.
    fn shows_parentheses(&self, _kind: &ItemKind, _path: &[String]) -> bool {
        true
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

    /// Adjusts a code block the markup parser made of a doc comment: its
    /// language where the comment leaves it to the reader, say. One written
    /// as a directive (`code-block`, `code`, `sourcecode`) is passed with
    /// the directive's argument as its language; options naming lines
    /// (`emphasize-lines`) then count those left. A block the
    /// extractor recorded as a node ([`lsdocs_apidoc::DocNode`]) is passed
    /// only if it has no language. By default, a block without one gets
    /// [`Language::code_language`].
    fn code_block(&self, block: &mut CodeBlock) {
        block
            .language
            .get_or_insert_with(|| self.code_language().to_owned());
    }

    /// The setting listing what to extract (`paths`, `crates`): its table
    /// entries may set `doc_format` and `doc_style` for the files under
    /// their `path`, over the plugin-wide settings.
    fn entries_option(&self) -> &str {
        "paths"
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
    /// relative paths start from. It runs on a blocking thread, once per
    /// session unless a file read changes, when the first hook needs it;
    /// it reports progress through `run` and returns `Err` once
    /// [`Run::cancelled`] is set (checked between files).
    fn extract(&self, options: &Value, root: &Path, run: &Run) -> Result<Extracted, String>;

    /// What the extraction depends on besides the plugin's version, its
    /// settings and the files read, such as a toolchain's version: the
    /// extraction cached in the stash is used only while it is the same.
    /// Empty by default.
    fn cache_key(&self) -> String {
        String::new()
    }

    /// An item's signature, as shown above its documentation.
    fn signature(&self, item: &Item) -> String {
        default_signature(item, self.separator())
    }

    /// The names in [`Language::signature`] that stand for other items,
    /// in order: each becomes a link if that item is documented, here or
    /// where the site's resolver finds it, and stays text if not. Those
    /// the extractor recorded, by default.
    fn signature_links(&self, item: &Item) -> Vec<SignatureLink> {
        let signature = item.signature.as_ref();
        signature.map_or_else(Vec::new, |s| s.links.clone())
    }

    /// The bytes of the item's own name in [`Language::signature`], from
    /// start to end, for renderers to show it as such; several if there is
    /// something else in it (`moveBy:to:`), none if it is not there. By
    /// default, where [`OwnName`] finds the last part of its path.
    fn signature_names(&self, item: &Item) -> Vec<[u32; 2]> {
        let path = names::written(&item.path);
        let name = path.last().map_or("", |name| name.as_ref());
        let search = OwnName {
            signature: &self.signature(item),
            name,
            separators: &[self.separator()],
            links: &self.signature_links(item),
            is_reexport: item.reexport_of.is_some(),
        };
        search.find()
    }

    /// Whether a re-export ([`Item::reexport_of`]) of an extracted item is
    /// one more name of it: directives, references and patterns take
    /// either, and lead to the one item. A module that re-exports it shows
    /// it if no other place does, or else where it is. In a class, it is
    /// only a name. Not by default: a
    /// re-export is an item of its own.
    fn reexports_are_names(&self) -> bool {
        false
    }

    /// The domain's vocabulary: its constructs, roles and aliases, from
    /// which every directive and role is built.
    fn vocabulary(&self) -> Vocabulary;

    /// The item a hand-written description of `construct` stands for:
    /// `signature` is the directive's argument, `scope` the module (or
    /// type) it is in. `None` if the signature makes no sense.
    fn describe(&self, construct: &Construct, signature: &str, scope: &[String]) -> Option<Item> {
        let signature = if construct.kind.is_callable() {
            named_as_written(self, signature)
        } else {
            Cow::Borrowed(signature)
        };
        let mut item =
            default_describe(construct.kind.clone(), &signature, scope, self.separator())?;
        item.construct = Some(construct.name.clone());
        Some(item)
    }
}

/// What [`Language::extract`] found.
#[derive(Debug, Clone, Default)]
pub struct Extracted {
    /// Top-level items, usually modules.
    pub items: Vec<Item>,
    /// The files read, so the pages are made again when one changes, and
    /// the directories they were found in, for when one is added.
    pub files: Vec<String>,
    /// What the sources say of groups themselves.
    pub groups: Vec<GroupDocs>,
    /// Problems found.
    pub diagnostics: Vec<Diagnostic>,
}

/// The settings every language package takes.
pub const FRAMEWORK_SETTINGS: &[(&str, lsdocs_plugin_sdk::config::Kind)] = {
    use lsdocs_plugin_sdk::config::Kind;
    &[
        ("private", Kind::Bool),
        ("doc_format", Kind::String),
        ("doc_style", Kind::String),
        ("primary", Kind::Bool),
        ("groups", Kind::Table),
        ("auto_directive_defaults", Kind::Table),
        ("image_root", Kind::String),
        ("pages", Kind::Table),
    ]
};

/// The options every language package takes.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Options {
    pub private: bool,
    pub doc_format: Option<String>,
    pub doc_style: Option<DocStyle>,
    /// Read by [`family::primary`]: a flag, or a domain name.
    pub primary: Value,
    /// The patterns of each group's items, for those without a tag.
    pub groups: BTreeMap<String, Vec<String>>,
    /// Read by [`defaults::AutoDefaults::of`].
    pub auto_directive_defaults: serde_json::Map<String, Value>,
    /// Where the relative images of doc comments are.
    pub image_root: Option<String>,
    /// Read by [`pages::settings::PageSettings::read`].
    pub pages: serde_json::Map<String, Value>,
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

/// What the plugin knows after `generate`, for `place` and `apply`: the one entry of
/// the collection `apidoc-<name>-index`, written by `generate`.
#[derive(Debug, Default, Serialize, Deserialize, Shape)]
pub(crate) struct State {
    /// The items roles resolve to: those described by hand and those an
    /// auto directive places, each at its page.
    pub index: Opaque<Index>,
    /// Every extracted item, with no page or anchor: where an auto
    /// directive's name is looked up, in its scope.
    pub extracted: Opaque<Index>,
    /// The extracted items (top-level, each with its members), for `auto`.
    pub items: Opaque<items::Items>,
    /// The doc comment syntax of each file an extracted item is in.
    pub syntax: Opaque<syntax::FileSyntaxes>,
    /// The placed doc comments, parsed once by `generate` for each page
    /// placing them, by page: what `place` shows.
    pub parsed: Opaque<BTreeMap<String, Vec<ParsedPiece>>>,
    /// The items in each group.
    pub groups: Opaque<groups::Groups>,
    /// The members each placed item's own doc comment places.
    pub laid_out: Opaque<showing::LaidOut>,
    /// Where links to each placed item go.
    pub owners: Opaque<showing::Owners>,
    /// The re-exports that are names of an item.
    pub names: Opaque<names::Names>,
    /// The anchors of the items that share their name with another.
    pub anchors: Opaque<anchors::Anchors>,
    /// The re-exports whose items are shown in their place, as no other
    /// place has them.
    pub in_place: Opaque<showing::ByItem<()>>,
}

/// A parsed doc comment piece: its key and nodes.
pub(crate) type ParsedPiece = (render::PieceKey, Vec<Node>);

impl State {
    /// The doc comments parsed for `page`.
    pub fn parsed_for(&self, page: &str) -> render::Parsed {
        self.parsed
            .0
            .get(page)
            .map(|pieces| pieces.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// The extracted item of `domain` at `path` (the last one, if two
    /// have it).
    pub fn item(&self, domain: &str, path: &[String]) -> Option<&Item> {
        self.items.0.at(domain, path).next_back()
    }

    /// The extracted items `path` is any name of, the last of each path
    /// first.
    pub fn find(&self, domain: &str, path: &[String]) -> Vec<&Item> {
        let names = &self.names.0;
        let at = |path: &[String]| -> Vec<&Item> {
            let items = self.items.0.at(domain, path).rev();
            items.flat_map(|item| self.named(domain, item)).collect()
        };
        let mut found = at(path);
        if found.is_empty()
            && let Some(own) = names.own(domain, path)
        {
            found = at(&own);
        }
        // One of another construct by the same name.
        match names.beside(domain, path) {
            Some(own) => found.extend(at(&own)),
            None => found.extend(at(&names::aside(path))),
        }
        found
    }

    /// The extracted items `item` is a name of, or itself.
    pub fn named<'s>(&'s self, domain: &str, item: &'s Item) -> Vec<&'s Item> {
        match self.names.0.stands_for(domain, &item.path) {
            Some(path) => self.items.0.at(domain, path).rev().collect(),
            None => vec![item],
        }
    }

    /// What an auto directive shows, doc comments read with `preset`.
    pub fn listing(&self, preset: Option<DocStyle>) -> showing::Listing<'_, '_> {
        showing::Listing {
            items: &self.items.0,
            names: &self.names.0,
            anchors: &self.anchors.0,
            laid_out: &self.laid_out.0,
            preset,
            in_place: &self.in_place.0,
        }
    }

    /// Every extracted item of `domain`, depth first.
    pub fn items_of(&self, domain: &str) -> impl DoubleEndedIterator<Item = &Item> {
        self.items
            .0
            .tops()
            .iter()
            .filter(move |top| top.domain.as_deref() == Some(domain))
            .flat_map(Item::walk)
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

/// An item an auto directive places: an entry of the collection
/// `apidoc-<name>-placed`, written by `collect` for the page (the entry's
/// source), in the order the page has them.
#[derive(Debug, Clone, Serialize, Deserialize, Shape)]
pub(crate) struct Placement {
    /// The domain whose auto directive it is.
    pub domain: String,
    /// The name, as written: an item's, or a group's.
    pub name: String,
    /// The construct of the directive: `function` for `auto-function`.
    pub construct: String,
    /// Whether it is `auto-group`, its construct then `group`.
    pub group: bool,
    /// The path of the item whose doc comment it is in; `None` on a page.
    pub within: Option<Vec<String>>,
    /// The anchor of that item, which tells it from another of its path.
    pub within_anchor: Option<String>,
    /// The anchor of the group's text it is in, if any.
    pub within_text: Option<String>,
    /// The scope it is written in.
    pub scope: Vec<String>,
    /// Whether its members are placed with it, if it says.
    pub members: Option<bool>,
    /// The dialect preset the doc comments are read with, if it has one.
    pub preset: Opaque<Option<DocStyle>>,
    /// Whether tables of its members, or of the group's items, come first,
    /// if it says.
    pub summary: Option<bool>,
    /// Whether the title and text of the group come first, if it says.
    pub text: Option<bool>,
    /// Whether its page is generated: written ones are where links go.
    pub generated: bool,
    /// Where the directive is.
    pub span: Opaque<Option<lsdocs_plugin_sdk::doctree::Span>>,
}

impl Placement {
    /// Sets what the directive leaves to `defaults`.
    fn fill(&mut self, defaults: &defaults::AutoDefaults) {
        self.members = self.members.or(defaults.no_members.map(|no| !no));
        self.summary = self.summary.or(defaults.with_summary);
        self.text = self.text.or(defaults.no_text.map(|no| !no));
    }

    /// Whether its members are placed with it.
    pub(crate) fn has_members(&self) -> bool {
        self.members.unwrap_or(true)
    }

    /// Whether it has a summary.
    pub(crate) fn has_summary(&self) -> bool {
        self.summary.unwrap_or(false)
    }

    /// Whether it shows the title and text of its group.
    pub(crate) fn has_text(&self) -> bool {
        self.group && self.text.unwrap_or(true)
    }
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

/// The `static-files` collection, which the site's link checker
/// (transform-links) reads: files that are not in the source directory,
/// but in the output.
pub const STATIC_FILES: Collection<StaticFileEntry> = Collection::new("static-files");

/// An entry of [`STATIC_FILES`]: a file links and images may point at. The
/// shape is the one the link checker defines.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Shape)]
pub struct StaticFileEntry {
    /// Its path in the output.
    pub path: OutputPath,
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
/// own: hand-placed items (`auto` and object directives), the markers of
/// the scope later roles resolve in, and names in doc comments that may be
/// references; the last two from `place` to `apply`, which removes them. Every apidoc plugin inserts them, so each defines them as
/// an override: two language plugins in one project do not clash.
const NODES: &[&str] = &["api-item", "api-scope", render::MENTION];

/// The node kinds of an item's parts, which only renderers read: overrides
/// too.
const PARTS: &[&str] = &["api-signature", "api-body", "api-field"];

/// The `collect` hook.
struct Collect<F> {
    family: Arc<F>,
    extractor: Arc<Extractor<F>>,
    described: Collection<DescribedItem>,
    placed: Collection<Placement>,
}

/// A placement `generate` is to look at.
struct Queued {
    placement: Placement,
    page: String,
    /// The file its span is in, if not the page: that of the item whose
    /// doc comment it is in.
    file: Option<String>,
    /// Whether what it places ranks as placed by a group (see
    /// [`showing::Owner::grouped`]).
    grouped: bool,
    /// Whether an `auto-group` placed it, or an item it is in the doc
    /// comment of.
    by_group: bool,
    /// Whether its doc comment was already seen on this page: placing it
    /// again is no mistake of its author's.
    again: bool,
    /// The items it is in the doc comments of, as `place` knows them: one
    /// placed inside itself is not shown again.
    inside: Vec<anchors::AnchorKey>,
    /// The items shown by the placements it is in, back to one of another
    /// domain (which `place` expands on its own), by their anchors.
    showing: Vec<Arc<BTreeSet<String>>>,
    /// The item it places, if known by its path: one shown in place of its
    /// re-export.
    item: Option<Vec<String>>,
}

/// A re-export a module lists, which shows its item if no other place does.
struct Reexport {
    path: Vec<String>,
    of: Vec<String>,
    /// The placement of the module, as [`Queued`] has it.
    placement: Placement,
    page: String,
    grouped: bool,
    inside: Vec<anchors::AnchorKey>,
    showing: Vec<Arc<BTreeSet<String>>>,
}

/// The `generate` hook.
struct Generate<F> {
    family: Arc<F>,
    extractor: Arc<Extractor<F>>,
    described: Collection<DescribedItem>,
    placed: Collection<Placement>,
    index: Collection<State>,
}

/// The `place` hook.
struct Place<F> {
    family: Arc<F>,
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
    let placed = Collection::new(leak(format!("{name}-placed")));
    let directives: Vec<String> = family_syntax(&*family, None)
        .directives
        .into_iter()
        .map(|d| d.name)
        .collect();
    let directives: Vec<&str> = directives.iter().map(String::as_str).collect();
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
    let extractor = Arc::new(Extractor::new(Arc::clone(&family), version));
    let for_defines = Arc::clone(&family);
    let for_settings = Arc::clone(&family);
    Plugin::new(name, version)
        .on_shutdown({
            let extractor = Arc::clone(&extractor);
            move |_| extractor.cancel()
        })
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
            // Before `collect`, which reads what its pages place.
            Hook::project("pages", Stage::Generate).writes_documents(),
            pages::Pages {
                family: Arc::clone(&family),
                extractor: Arc::clone(&extractor),
            },
        )
        .hook(
            // In `generate`, after the hooks that generate pages (500) and
            // those that bring in or leave out content (600), so it sees
            // every page as it will be. Sent the pages with one of
            // the domains' directives: a page without one describes and
            // places nothing.
            directives
                .iter()
                .fold(
                    Hook::document("collect", Stage::Generate).priority(Priority::LATE),
                    |h, d| h.reads_directive(d),
                )
                .writes(&described)
                .writes(&placed),
            Collect {
                family: Arc::clone(&family),
                extractor: Arc::clone(&extractor),
                described,
                placed,
            },
        )
        .hook(
            // After `collect`, which it reads.
            Hook::project("generate", Stage::Generate)
                .priority(800)
                .reads(&described)
                .reads(&placed)
                .writes(&index)
                .writes(&LINK_TARGETS)
                .writes(&LINK_ROLES)
                .writes(&STATIC_FILES)
                .writes(&FILES),
            Generate {
                family: Arc::clone(&family),
                extractor: Arc::clone(&extractor),
                placed,
                described,
                index,
            },
        )
        .hook(
            // Sent the pages with one of the domains' directives. Writes
            // every node kind: `auto` inserts doc comments parsed by the
            // project's parsers, which may hold any. In `draft`, so every
            // plugin reads a doc comment as if written on the page: the
            // hooks later in `draft` that expand or collect, and those of
            // every later stage.
            directives
                .iter()
                .fold(Hook::document("place", Stage::Draft), |h, d| {
                    h.reads_directive(d)
                })
                .reads(&index)
                .writes_all_nodes(),
            Place {
                family: Arc::clone(&family),
                index,
            },
        )
        .hook(
            // Sent the pages with a role, a hand-placed item (whose scope
            // its roles resolve in) or a scope marker (to remove). Early in
            // `edit`, before the hooks that read the links and pending
            // references it writes.
            roles
                .iter()
                .fold(
                    Hook::document("apply", Stage::Edit).priority(Priority::EARLY),
                    |h, r| h.reads_role(r),
                )
                .reads_custom(NODES)
                .reads(&index)
                // Links and references for roles; scope markers it removes.
                .writes_nodes([
                    Kind::Link,
                    Kind::PendingReference,
                    Kind::InlineCode,
                    Kind::Text,
                ])
                .writes_custom(&["api-scope", render::MENTION]),
            Apply { family, index },
        )
        .cacheable()
}

/// What the plugin defines: its domains' directives and roles
/// (`syntax`), and the custom node kinds it inserts ([`NODES`]
/// and [`PARTS`]).
pub(crate) fn defines(syntax: Syntax) -> Defines {
    Defines {
        nodes: NODES
            .iter()
            .chain(PARTS)
            .map(|kind| NodeDefinition {
                name: format!("custom:{kind}"),
                is_override: true,
                ..NodeDefinition::default()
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
    // Those of every auto directive.
    let auto_options = |no_members: &str| {
        options(&[
            ("no-members", OptionSyntax::Flag, no_members),
            (
                "with-members",
                OptionSyntax::Flag,
                "Shows the members where the settings leave them out by default.",
            ),
            (
                "with-summary",
                OptionSyntax::Flag,
                "Lists the members in tables first, each with a link and the first \
                 paragraph of its doc comment. With `no-members`, only that.",
            ),
            (
                "no-summary",
                OptionSyntax::Flag,
                "Shows no summary where the settings add one by default.",
            ),
            (
                "dialect-preset",
                OptionSyntax::Required,
                "How the doc comments are read, whatever the settings say: `plain`, \
                 `google`, `numpy`, `sphinx`, `doxygen` or `jsdoc`.",
            ),
        ])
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
                        "Inserts the extracted documentation of {what}.\n\nArgument: its name."
                    )),
                    required_arguments: 1,
                    // `operator new` is a name.
                    final_argument_whitespace: true,
                    options: auto_options("Leaves out the item's members."),
                    argument: ArgumentSyntax::Text,
                    ..DirectiveSyntax::default()
                },
            ));
        }
    }
    directives.push((
        "auto-group".to_owned(),
        DirectiveSyntax {
            description: Some(format!(
                "Places every {lang} item in a group, after the group's title and text; in a \
                 doc comment, those among the members of its item.\n\nArgument: the group's name."
            )),
            required_arguments: 1,
            final_argument_whitespace: true,
            options: auto_options("Leaves out the members of each item.")
                .into_iter()
                .chain(options(&[
                    (
                        "no-text",
                        OptionSyntax::Flag,
                        "Leaves out the title and text of the group.",
                    ),
                    (
                        "with-text",
                        OptionSyntax::Flag,
                        "Shows the title and text of the group where the settings leave \
                         them out by default.",
                    ),
                ]))
                .collect(),
            argument: ArgumentSyntax::Text,
            ..DirectiveSyntax::default()
        },
    ));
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

/// The family's language of `domain`.
fn language_of<'a, F: Family>(family: &'a F, domain: &str) -> Option<&'a F::Language> {
    family.languages().iter().find(|l| l.domain() == domain)
}

/// The error of an extraction that failed, naming the languages.
fn extract_error<F: Family>(family: &F, error: &str) -> PluginError {
    let names: Vec<&str> = family.languages().iter().map(Language::name).collect();
    PluginError::new(format!("{}: {error}", names.join("/")))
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

impl<F: Family> InspectDocument for Collect<F> {
    async fn run(
        &self,
        doc: &Document,
        out: &mut DocumentOutput,
        ctx: &Context,
    ) -> PluginResult<()> {
        let (options, _) = read_options(&*self.family, ctx.settings())?;
        // Every build needs the extraction: start it now, on the first page.
        self.extractor.start(ctx);
        // An author's page may have the key too.
        let generated = options.pages.contains_key("root")
            && doc.metadata.get("generated") == Some(&Value::Bool(true));
        for language in self.family.languages() {
            let defaults = defaults::AutoDefaults::of(&options, language.domain());
            for mut placement in domain::placed(language, doc) {
                placement.fill(&defaults);
                placement.generated = generated;
                out.add(&self.placed, placement)?;
            }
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
        let (options, _) = read_options(family, ctx.settings())?;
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
        let extracted = self
            .extractor
            .refresh(ctx)
            .await
            .map_err(|e| extract_error(family, &e))?;
        for diagnostic in &extracted.diagnostics {
            out.diagnostic(diagnostic.clone());
        }
        for (file, _) in &extracted.files {
            out.depends_on(file.clone());
        }
        let prepare::Prepared {
            items,
            names,
            anchors,
            syntax,
            groups: found,
            diagnostics,
        } = prepare::items(family, &options, &extracted, ctx)?;
        for diagnostic in diagnostics {
            out.diagnostic(diagnostic);
        }
        state.names = Opaque(names);
        state.anchors = Opaque(anchors);
        state.syntax = Opaque(syntax);
        state.groups = Opaque(found);
        // Every extracted item, where auto directives look names up.
        for top in items.tops() {
            let Some(domain) = top.domain.as_deref() else {
                continue;
            };
            if language_of(family, domain).is_none() {
                continue;
            }
            for item in top.walk() {
                if state.names.0.stands_for(domain, &item.path).is_some() {
                    continue; // A name of the item it stands for.
                }
                if names::is_aside(&item.path) {
                    continue; // Found by the item beside it.
                }
                let names = state.names.0.of(domain, &item.path);
                for path in std::iter::once(item.path.clone()).chain(names) {
                    state.extracted.0.add(Entry {
                        domain: domain.to_owned(),
                        path,
                        object_type: object_type(domain, &item.kind, item.construct.as_deref()),
                        kind: item.kind.clone(),
                        page: String::new(),
                        anchor: lsdocs_apidoc::anchor(domain, &item.path),
                    });
                }
            }
        }
        state.items = Opaque(items);
        let syntax = state.syntax.0.clone();
        // One renderer and vocabulary per domain, for every placement.
        let renderers: Vec<_> = languages
            .iter()
            .map(|l| {
                let renderer = render::Renderer::new(l, &options, &syntax, ctx).copying_images();
                (l, l.vocabulary(), renderer)
            })
            .collect();
        // Each placed item, at the showing links go to; a misplaced or
        // missing one is `place`'s to report. Its doc comment is parsed
        // here, once per page placing it, for `place` to show; what it
        // describes is indexed at that page, and what it places is placed
        // there in turn.
        let mut owners = showing::Owners::default();
        let mut laid_out = showing::LaidOut::default();
        let mut parsed: BTreeMap<String, render::Parsed> = BTreeMap::new();
        // The doc comments seen on each page.
        let mut walked: BTreeSet<(String, anchors::AnchorKey)> = BTreeSet::new();
        // Diagnostics of a doc comment parsed again for another page or
        // placement are reported once.
        let mut reported: Vec<lsdocs_plugin_sdk::protocol::Diagnostic> = Vec::new();
        // Those placed by name first, in document order; then the groups
        // on pages, by the pages' source paths. Those on written pages come
        // before those on generated ones. The first showing of an item owns
        // it.
        let (mut by_group, mut by_name): (Vec<Queued>, Vec<Queued>) = ctx
            .entries(&self.placed)?
            .iter()
            .map(|e| Queued {
                placement: e.value.clone(),
                page: e.source.clone().unwrap_or_default(),
                file: None,
                grouped: e.value.group,
                by_group: e.value.group,
                again: false,
                inside: Vec::new(),
                showing: Vec::new(),
                item: None,
            })
            .partition(|q| q.grouped);
        by_name.sort_by_key(|q| q.placement.generated);
        by_group.sort_by(|a, b| {
            let rank = |q: &Queued| (q.placement.generated, q.page.clone());
            rank(a).cmp(&rank(b))
        });
        let mut queue: std::collections::VecDeque<Queued> =
            by_name.into_iter().chain(by_group).collect();
        // The re-exports listed so far, and those that show their item.
        let mut reexports: std::collections::VecDeque<Reexport> = std::collections::VecDeque::new();
        loop {
            let Some(queued) = queue.pop_front() else {
                // All else is placed.
                let Some(r) = reexports.pop_front() else {
                    break;
                };
                let domain = r.placement.domain.clone();
                let key = (domain.clone(), r.path.clone());
                if !state.in_place.0.0.contains_key(&key)
                    && state
                        .items
                        .0
                        .at(&domain, &r.of)
                        .any(|i| owners.0.contains_key(&state.anchors.0.key(&domain, i)))
                {
                    continue;
                }
                state.in_place.0.0.insert(key, ());
                queue.push_back(Queued {
                    placement: r.placement,
                    page: r.page,
                    file: None,
                    grouped: r.grouped,
                    by_group: true,
                    again: true,
                    inside: r.inside,
                    showing: r.showing,
                    item: Some(r.of),
                });
                continue;
            };
            let Queued {
                placement,
                page,
                file,
                grouped,
                by_group,
                again,
                inside,
                showing: enclosing,
                item: known,
            } = queued;
            let domain = placement.domain.clone();
            let Some((language, vocabulary, renderer)) =
                renderers.iter().find(|(l, _, _)| l.domain() == domain)
            else {
                continue;
            };
            let renderer = &renderer.with_preset(placement.preset.0);
            let found = match &known {
                Some(path) => state.items.0.at(&domain, path).collect(),
                None => match showing::resolve(*language, &state, vocabulary, &placement) {
                    Ok(items) => items,
                    // Its text may place other groups.
                    Err(domain::AutoMiss::EmptyGroup) => Vec::new(),
                    Err(_) => continue,
                },
            };
            let items: Vec<Item> = found.into_iter().cloned().collect();
            // Placements found in the doc comments, placed next, before
            // later pages' own: the first page in document order owns.
            let mut nested = Vec::new();
            let text = Some(&placement)
                .filter(|p| p.has_text() && known.is_none())
                .and_then(|p| showing::description(&state, p).text)
                .filter(|text| {
                    !inside.contains(&text.key())
                        && !enclosing.iter().any(|shown| shown.contains(&text.anchor))
                });
            if let Some(shown) = text {
                let (key, text) = (shown.key(), shown.item);
                let page_parsed = parsed.entry(page.clone()).or_default();
                let pieces = renderer.parse_docs(&[&text], &page, page_parsed).await;
                page_parsed.extend(pieces);
                let keys = renderer.piece_keys(&text);
                let pieces = keys.iter().filter_map(|key| page_parsed.get(key));
                let nodes: Vec<Node> = pieces.flatten().cloned().collect();
                let again = owners.0.contains_key(&key);
                let mut now = enclosing.clone();
                now.push(Arc::new([key.1.clone()].into()));
                for language in languages {
                    let own = language.domain();
                    let (described, placed) =
                        domain::found_in_group(language, &nodes, &text.path, &key.1, &placement);
                    for (path, kind, construct) in described.into_iter().filter(|_| !again) {
                        state.index.0.add(Entry {
                            domain: own.to_owned(),
                            anchor: lsdocs_apidoc::anchor(own, &path),
                            object_type: object_type(own, &kind, construct.as_deref()),
                            path,
                            kind,
                            page: page.clone(),
                        });
                    }
                    nested.extend(placed.into_iter().map(|mut p| {
                        p.preset.0 = p.preset.0.or(placement.preset.0);
                        p.generated = placement.generated;
                        p.fill(&defaults::AutoDefaults::of(&options, own));
                        Queued {
                            by_group: true,
                            file: p.span.0.and_then(|_| renderer.file(&text)),
                            showing: if own == domain {
                                now.clone()
                            } else {
                                Vec::new()
                            },
                            placement: p,
                            page: page.clone(),
                            grouped,
                            again,
                            inside: inside.iter().chain([&key]).cloned().collect(),
                            item: None,
                        }
                    }));
                }
                owners.0.entry(key).or_insert(showing::Owner {
                    page: page.clone(),
                    grouped,
                    by_group: true,
                    generated: placement.generated,
                });
            }
            for item in &items {
                let own = state.anchors.0.key(&domain, item);
                let owner = owners.0.get_mut(&own);
                if let Some(owner) = owner
                    && !by_group
                    && !again
                {
                    if owner.by_group {
                        // Named for the first time.
                        owner.by_group = false;
                    } else if !owner.generated && !placement.generated {
                        let mut d = warning(
                            placement.span.0,
                            format!(
                                "`{domain}:auto-{}`: `{}` is already placed on `{}`",
                                placement.construct, placement.name, owner.page
                            ),
                        );
                        d.source = Some(file.as_ref().unwrap_or(&page).clone());
                        out.diagnostic(d);
                    }
                }
                // Inside its own doc comment, `place` does not show it again.
                if inside.contains(&own) || enclosing.iter().any(|s| s.contains(&own.1)) {
                    continue;
                }
                if placement.has_summary() {
                    // Before `place` shows it, as its images are copied.
                    let known = parsed.entry(page.clone()).or_default();
                    let pieces = renderer
                        .parse_summary(item, placement.group, &page, &state, known)
                        .await;
                    known.extend(pieces);
                }
                let from = nested.len();
                let mut shown: Vec<&Item> = Vec::new();
                // Each with how many of the items around it are open, and
                // whether it is a name in a class or the like: only a module
                // shows an item in the place of a name.
                let mut stack = vec![(item, 0, false)];
                let mut around: Vec<anchors::AnchorKey> = Vec::new();
                while let Some((one, depth, only_name)) = stack.pop() {
                    if !only_name
                        && let Some(of) = state.names.0.stands_for(&domain, &one.path)
                        && state.items.0.at(&domain, of).any(|i| !i.kind.is_module())
                    {
                        reexports.push_back(Reexport {
                            path: one.path.clone(),
                            of: of.to_vec(),
                            placement: placement.clone(),
                            page: page.clone(),
                            grouped,
                            inside: inside.iter().chain(&around).cloned().collect(),
                            showing: enclosing.clone(),
                        });
                    }
                    shown.push(one);
                    around.truncate(depth);
                    let key = state.anchors.0.key(&domain, one);
                    around.push(key.clone());

                    let page_parsed = parsed.entry(page.clone()).or_default();
                    let pieces = renderer.parse_docs(&[one], &page, page_parsed).await;
                    page_parsed.extend(pieces);
                    let again = !walked.insert((page.clone(), key.clone()));
                    // The pieces of each of its doc comments in document
                    // order, as `place` walks them, and its file.
                    let comments: Vec<(Option<String>, Vec<Node>)> = one
                        .declarations()
                        .map(|declared| {
                            let keys = renderer.piece_keys(declared);
                            let pieces = keys.iter().filter_map(|k| page_parsed.get(k));
                            let nodes = pieces.flatten().cloned().collect();
                            (renderer.file(declared), nodes)
                        })
                        .collect();
                    // What the doc comment describes and places, in the
                    // scope of its item, for every domain of the family.
                    let read_before = laid_out.0.get(&key).is_some_and(|readings| {
                        readings.iter().any(|(p, _)| *p == placement.preset.0)
                    });
                    for language in languages {
                        let mut described = Vec::new();
                        let mut placed = Vec::new();
                        let mut files = Vec::new();
                        for (file, nodes) in &comments {
                            let found = domain::found_in(language, nodes, &one.path, &key.1);
                            described.extend(found.0);
                            files.extend(found.1.iter().map(|_| file.clone()));
                            placed.extend(found.1);
                        }
                        for p in &mut placed {
                            p.preset.0 = p.preset.0.or(placement.preset.0);
                            p.generated = placement.generated;
                            p.fill(&defaults::AutoDefaults::of(&options, language.domain()));
                        }
                        // At the item's own: where links to it go.
                        for (path, kind, construct) in described
                            .into_iter()
                            .filter(|_| !owners.0.contains_key(&key))
                        {
                            let domain = language.domain();
                            state.index.0.add(Entry {
                                domain: domain.to_owned(),
                                anchor: lsdocs_apidoc::anchor(domain, &path),
                                object_type: object_type(domain, &kind, construct.as_deref()),
                                path,
                                kind,
                                page: page.clone(),
                            });
                        }
                        // The members it places are not listed after it.
                        if language.domain() == domain && !read_before {
                            // By what they place: a re-export its item.
                            let direct: BTreeMap<&[String], Vec<&Item>> =
                                one.members.iter().fold(BTreeMap::new(), |mut direct, m| {
                                    let of = state.names.0.stands_for(&domain, &m.path);
                                    direct
                                        .entry(of.unwrap_or(&m.path))
                                        .or_insert_with(Vec::new)
                                        .push(m);
                                    direct
                                });
                            // Those in the text of a group it places too.
                            let mut all = placed.clone();
                            let mut texts = inside.clone();
                            let mut next = 0;
                            while let Some(p) = all.get(next).cloned() {
                                next += 1;
                                let text = Some(&p)
                                    .filter(|p| p.has_text())
                                    .and_then(|p| showing::description(&state, p).text)
                                    .filter(|text| !texts.contains(&text.key()));
                                let Some(text) = text else {
                                    continue;
                                };
                                texts.push(text.key());
                                let renderer = renderer.with_preset(p.preset.0);
                                let known = parsed.entry(page.clone()).or_default();
                                let pieces = renderer.parse_docs(&[&text.item], &page, known).await;
                                known.extend(pieces);
                                let keys = renderer.piece_keys(&text.item);
                                let pieces = keys.iter().filter_map(|k| known.get(k));
                                let nodes: Vec<Node> = pieces.flatten().cloned().collect();
                                let scope = &text.item.path;
                                let found = domain::found_in_group(
                                    language,
                                    &nodes,
                                    scope,
                                    &text.anchor,
                                    &p,
                                );
                                all.extend(found.1.into_iter().map(|mut inner| {
                                    inner.preset.0 = inner.preset.0.or(p.preset.0);
                                    let own = language.domain();
                                    inner.fill(&defaults::AutoDefaults::of(&options, own));
                                    inner
                                }));
                            }
                            let members: Vec<String> = all
                                .iter()
                                .filter_map(|p| {
                                    showing::resolve(language, &state, vocabulary, p).ok()
                                })
                                .flatten()
                                .flat_map(|i| {
                                    let members = direct.get(i.path.as_slice());
                                    members
                                        .into_iter()
                                        .flatten()
                                        .filter(|m| m.kind == i.kind || m.reexport_of.is_some())
                                })
                                .map(|m| state.anchors.0.of(&domain, m))
                                .collect();
                            if !members.is_empty() {
                                let of_item = laid_out.0.entry(key.clone()).or_default();
                                of_item.push((placement.preset.0, members));
                            }
                        }
                        // Shown before, so was all it places.
                        let again = again || owners.0.contains_key(&key);
                        nested.extend(placed.into_iter().zip(files).map(|(p, file)| Queued {
                            by_group: by_group || p.group,
                            // Its span is in the doc comment's file.
                            file: p.span.0.and(file),
                            placement: p,
                            page: page.clone(),
                            grouped,
                            again,
                            inside: inside.iter().chain(&around).cloned().collect(),
                            showing: Vec::new(),
                            item: None,
                        }));
                    }
                    if placement.has_members() {
                        let listing = showing::Listing {
                            items: &state.items.0,
                            names: &state.names.0,
                            anchors: &state.anchors.0,
                            laid_out: &laid_out,
                            preset: placement.preset.0,
                            in_place: &state.in_place.0,
                        };
                        let members = listing.listed(one, &domain);
                        let only_names = !one.kind.is_module();
                        let members = members.into_iter().rev();
                        stack.extend(members.map(|m| (m, depth + 1, only_names)));
                    }
                }
                let mut now = enclosing.clone();
                now.push(Arc::new(
                    shown
                        .iter()
                        .map(|i| state.anchors.0.of(&domain, i))
                        .collect(),
                ));
                for q in &mut nested[from..] {
                    if q.placement.domain == domain {
                        q.showing.clone_from(&now);
                    }
                }
                for item in shown {
                    let key = state.anchors.0.key(&domain, item);
                    let anchor = key.1.clone();
                    if owners.0.contains_key(&key) {
                        continue;
                    }
                    owners.0.insert(
                        key,
                        showing::Owner {
                            page: page.clone(),
                            grouped,
                            by_group,
                            generated: placement.generated,
                        },
                    );
                    if state.names.0.stands_for(&domain, &item.path).is_some()
                        || names::is_aside(&item.path)
                    {
                        continue; // Links go to the item.
                    }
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
                        domain: domain.clone(),
                        path: item.path.clone(),
                        object_type: object_type(&domain, &item.kind, item.construct.as_deref()),
                        kind: item.kind.clone(),
                        page: page.clone(),
                        anchor: anchor.clone(),
                    });
                    for path in state.names.0.of(&domain, &item.path) {
                        state.index.0.add(Entry {
                            domain: domain.clone(),
                            path,
                            object_type: object_type(
                                &domain,
                                &item.kind,
                                item.construct.as_deref(),
                            ),
                            kind: item.kind.clone(),
                            page: page.clone(),
                            anchor: anchor.clone(),
                        });
                    }
                }
            }
            for q in nested.into_iter().rev() {
                queue.push_front(q);
            }
            for diagnostic in renderer.take_diagnostics() {
                if !reported.contains(&diagnostic) {
                    reported.push(diagnostic.clone());
                    out.diagnostic(diagnostic);
                }
            }
        }
        for (_, _, renderer) in &renderers {
            let found = renderer.images().take();
            for file in found.files {
                out.depends_on(file);
            }
            for path in found.known {
                let path = OutputPath(path);
                out.add(&STATIC_FILES, StaticFileEntry { path })?;
            }
            for (path, content) in found.copied {
                out.add(&FILES, FileEntry::new(path, FileContent::Bytes(content)))?;
            }
        }
        state.laid_out = Opaque(laid_out);
        state.owners = Opaque(owners);
        state.parsed = Opaque(
            parsed
                .into_iter()
                .map(|(page, pieces)| (page, pieces.into_iter().collect()))
                .collect(),
        );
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

impl<F: Family> RewriteDocument for Place<F> {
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
        // Again while a doc comment placed may hold directives of a domain
        // before its own.
        loop {
            let mut placed = false;
            for language in family.languages() {
                let bare = primary.as_deref() == Some(language.domain());
                let renderer = render::Renderer::new(language, &options, &state.syntax.0, ctx)
                    .bare(bare)
                    .on_page(document);
                placed |=
                    domain::expand_page(language, state, &renderer, document, &mut diagnostics)
                        .await;
            }
            if !placed || family.languages().len() == 1 {
                break;
            }
        }
        showing::settle(&mut document.children);
        // A doc comment shown many times has its problems reported once:
        // theirs are the ones not at a place on the page.
        let mut in_docs: Vec<Diagnostic> = Vec::new();
        for diagnostic in diagnostics {
            if diagnostic.span.is_none() || diagnostic.source.is_some() {
                if in_docs.contains(&diagnostic) {
                    continue;
                }
                in_docs.push(diagnostic.clone());
            }
            out.diagnostic(diagnostic);
        }
        Ok(())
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
        let (_, primary) = read_options(family, ctx.settings())?;
        let entries = ctx.entries(&self.index)?;
        let empty = State::default();
        let state = entries.first().map_or(&empty, |e| &e.value);
        let mut diagnostics = Vec::new();
        for language in family.languages() {
            let bare = primary.as_deref() == Some(language.domain());
            let fallback = language.vocabulary().fallback;
            let lookup = domain::Lookup::new(&state.index.0, &fallback).bare(bare);
            domain::resolve_page(language, &lookup, document, &mut diagnostics);
        }
        let domains: Vec<&str> = family.languages().iter().map(Language::domain).collect();
        domain::strip_scope_markers(&mut document.children, &domains);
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

/// A pattern of a setting, of the names of one language's items.
#[derive(Debug, Clone)]
pub(crate) struct ItemPattern {
    /// The ways to read it.
    names: Vec<Pattern>,
    /// The kinds of what it fits ([`Language::kinds_in_name`]).
    kinds: Vec<ItemKind>,
}

impl ItemPattern {
    /// Whether it fits `item`, whose names besides its own are `others`.
    pub fn fits(&self, item: &Item, others: &[Vec<String>]) -> bool {
        is_of(&self.kinds, &item.kind)
            && std::iter::once(&item.path)
                .chain(others)
                .any(|path| self.names.iter().any(|names| names.matches(path)))
    }
}

/// The pattern `text` of a setting, written as `language` does. As in
/// references, `::` may separate names of a language that writes `.`; what
/// is after the first may be part of a name (`Shape::add::`). An error says
/// what is wrong with it.
fn read_pattern(language: &impl Language, text: &str) -> Result<ItemPattern, String> {
    let separator = language.separator();
    let text = text.trim();
    let read = language.read_name(text);
    let mut ways = vec![read.to_string()];
    if separator != "::" && read.contains("::") {
        ways.push(read.replacen("::", separator, 1));
        ways.push(read.replace("::", separator));
    }
    let names = ways
        .iter()
        .map(|way| Pattern::parse(way, separator))
        .collect::<Result<_, _>>()
        // Of the pattern as it is written.
        .map_err(|problem| Pattern::parse(text, separator).err().unwrap_or(problem))?;
    Ok(ItemPattern {
        names,
        kinds: language.kinds_in_name(text),
    })
}

/// Whether `kind` is one of `kinds`, those a name says it is of
/// ([`Language::kinds_in_name`]).
fn is_of(kinds: &[ItemKind], kind: &ItemKind) -> bool {
    kinds.is_empty() || kinds.contains(kind)
}

/// What `find` finds of each of `kinds` in turn, the first that is not
/// missing; of any kind if there are none.
fn resolve_kinds<'i>(
    kinds: &[ItemKind],
    find: impl Fn(&dyn Fn(&ItemKind) -> bool) -> Resolved<'i>,
) -> Resolved<'i> {
    if kinds.is_empty() {
        return find(&|_| true);
    }
    let mut found = kinds.iter().map(|of| find(&|kind| kind == of));
    found
        .find(|found| !matches!(found, Resolved::Missing))
        .unwrap_or(Resolved::Missing)
}

/// `signature`, of something that can be called, with the name it starts
/// with as [`Language::read_name`] reads it.
fn named_as_written<'s, L: Language + ?Sized>(language: &L, signature: &'s str) -> Cow<'s, str> {
    let signature = signature.trim_start();
    let end = signature
        .find(|c: char| matches!(c, '(' | '<') || c.is_whitespace())
        .unwrap_or(signature.len());
    let (name, rest) = signature.split_at(end);
    match language.read_name(name) {
        Cow::Borrowed(read) if read == name => Cow::Borrowed(signature),
        read => Cow::Owned(format!("{read}{rest}")),
    }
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
/// anchor, `id`, as an object of the language's domain (for inventories).
fn object_target(
    language: &impl Language,
    object_type: &str,
    path: &[String],
    id: String,
    span: Option<lsdocs_plugin_sdk::doctree::Span>,
) -> lsdocs_plugin_sdk::doctree::Node {
    lsdocs_plugin_sdk::doctree::ObjectTarget {
        span,
        id,
        domain: language.domain().to_owned(),
        kind: object_type.to_owned(),
        name: path.join(language.separator()),
        display: None,
    }
    .into()
}
