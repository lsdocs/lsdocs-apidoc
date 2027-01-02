//! The API model: items, their signatures and where they are.

use std::collections::BTreeMap;
use std::ops::Range;

use serde::{Deserialize, Serialize};

/// What kind of thing an [`Item`] is. The kinds are shared by every
/// language; a language with something else uses [`ItemKind::Other`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    /// A module (a Python module, a Rust module, a TypeScript file).
    Module,
    /// A package of modules.
    Package,
    /// A namespace (C++, TypeScript).
    Namespace,
    /// A class.
    Class,
    /// A struct.
    Struct,
    /// A union.
    Union,
    /// An interface.
    Interface,
    /// A trait.
    Trait,
    /// An enumeration.
    Enum,
    /// A variant or enumerator of an enumeration.
    Variant,
    /// A free function.
    Function,
    /// A function that belongs to a type.
    Method,
    /// A constructor.
    Constructor,
    /// A field of a struct or class.
    Field,
    /// A property (computed or declared).
    Property,
    /// A constant.
    Constant,
    /// A variable.
    Variable,
    /// A type alias.
    TypeAlias,
    /// A macro.
    Macro,
    /// Anything else, by the language's own name for it.
    Other(String),
}

impl ItemKind {
    /// The kind's name in lower case, as shown to readers: `class`,
    /// `type alias`, or an [`ItemKind::Other`]'s own name.
    pub fn label(&self) -> &str {
        match self {
            ItemKind::Module => "module",
            ItemKind::Package => "package",
            ItemKind::Namespace => "namespace",
            ItemKind::Class => "class",
            ItemKind::Struct => "struct",
            ItemKind::Union => "union",
            ItemKind::Interface => "interface",
            ItemKind::Trait => "trait",
            ItemKind::Enum => "enum",
            ItemKind::Variant => "variant",
            ItemKind::Function => "function",
            ItemKind::Method => "method",
            ItemKind::Constructor => "constructor",
            ItemKind::Field => "field",
            ItemKind::Property => "property",
            ItemKind::Constant => "constant",
            ItemKind::Variable => "variable",
            ItemKind::TypeAlias => "type alias",
            ItemKind::Macro => "macro",
            ItemKind::Other(name) => name,
        }
    }

    /// Whether items of this kind hold others and get a page of their own
    /// when pages are made per module.
    pub fn is_module(&self) -> bool {
        matches!(
            self,
            ItemKind::Module | ItemKind::Package | ItemKind::Namespace
        )
    }

    /// Whether this is a kind of type (class, struct, enum, ...).
    pub fn is_type(&self) -> bool {
        matches!(
            self,
            ItemKind::Class
                | ItemKind::Struct
                | ItemKind::Union
                | ItemKind::Interface
                | ItemKind::Trait
                | ItemKind::Enum
                | ItemKind::TypeAlias
        )
    }

    /// Sphinx's object type for items of this kind in `domain` (`py`,
    /// `c`, `cpp`, `js`, ...), as inventories (`objects.inv`) name it.
    pub fn objtype(&self, domain: &str) -> &str {
        let c_like = matches!(domain, "c" | "cpp");
        let py_like = matches!(domain, "py" | "js" | "ts");
        match self {
            ItemKind::Module | ItemKind::Package => "module",
            ItemKind::Namespace => "namespace",
            ItemKind::Class => "class",
            ItemKind::Struct if domain == "cpp" => "class",
            ItemKind::Struct => "struct",
            ItemKind::Union => "union",
            ItemKind::Interface => "interface",
            ItemKind::Trait => "trait",
            ItemKind::Enum => "enum",
            ItemKind::Variant if c_like => "enumerator",
            ItemKind::Variant if py_like => "attribute",
            ItemKind::Variant => "variant",
            ItemKind::Function => "function",
            ItemKind::Method | ItemKind::Constructor if c_like => "function",
            ItemKind::Method | ItemKind::Constructor => "method",
            ItemKind::Field | ItemKind::Constant | ItemKind::Variable if c_like => "member",
            ItemKind::Field if py_like => "attribute",
            ItemKind::Field => "field",
            ItemKind::Property if matches!(domain, "js" | "ts") => "attribute",
            ItemKind::Property => "property",
            ItemKind::Constant | ItemKind::Variable if py_like => "data",
            ItemKind::Constant => "constant",
            ItemKind::Variable => "variable",
            ItemKind::TypeAlias => "type",
            ItemKind::Macro => "macro",
            ItemKind::Other(name) => name,
        }
    }

    /// Whether this is a kind of function.
    pub fn is_callable(&self) -> bool {
        matches!(
            self,
            ItemKind::Function | ItemKind::Method | ItemKind::Constructor | ItemKind::Macro
        )
    }

    /// Whether a link to one shows `()` after its name: functions, methods
    /// and constructors, not macros (an object-like macro takes no
    /// arguments, and Sphinx's `c:macro` links show none).
    pub fn links_with_parentheses(&self) -> bool {
        matches!(
            self,
            ItemKind::Function | ItemKind::Method | ItemKind::Constructor
        )
    }
}

/// Who can use an item.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    /// Anyone.
    #[default]
    Public,
    /// Subclasses (and the like).
    Protected,
    /// Its own package or crate.
    Internal,
    /// Only where it is defined.
    Private,
}

/// Where an item is defined.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Location {
    /// The file, as the extractor names it (usually relative to the
    /// project).
    pub file: String,
    /// The line, from 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
}

/// How a parameter is passed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParamKind {
    /// An ordinary parameter.
    #[default]
    Normal,
    /// The receiver (`self`, `this`).
    Receiver,
    /// Only by position (Python's before `/`).
    PositionalOnly,
    /// Only by name (Python's after `*`).
    KeywordOnly,
    /// Any number of positional arguments (`*args`, `...rest`).
    Variadic,
    /// Any number of named arguments (`**kwargs`).
    KeywordVariadic,
}

/// A parameter of a callable.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Param {
    /// The name.
    pub name: String,
    /// The type, as written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ty: Option<String>,
    /// The default value, as written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    /// How it is passed.
    #[serde(default, skip_serializing_if = "is_default")]
    pub kind: ParamKind,
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// A callable's (or a generic type's) signature. Types are kept as
/// written; languages format them ([`Signature::text`] can hold a
/// signature exactly as the source has it).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Signature {
    /// Generic parameters, each as written (`T: Clone`, `K extends string`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub generics: Vec<String>,
    /// The parameters.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<Param>,
    /// The return type, as written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returns: Option<String>,
    /// Modifiers such as `async`, `static`, `const`, `unsafe`, `abstract`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modifiers: Vec<String>,
    /// The whole signature as the source writes it, if the extractor
    /// prefers that to formatting the parts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The names in the signature that stand for other items, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<SignatureLink>,
}

impl Signature {
    /// Replaces the bytes `range` of [`text`](Self::text), if there are
    /// such, with `with`: the links after it move, those in it are gone.
    pub fn replace(&mut self, range: Range<usize>, with: &str) {
        let Some(text) = self
            .text
            .as_mut()
            .filter(|t| t.get(range.clone()).is_some())
        else {
            return;
        };
        text.replace_range(range.clone(), with);
        let moved = |at: u32| {
            let at = at as usize - range.end + range.start + with.len();
            u32::try_from(at).unwrap_or(u32::MAX)
        };
        self.links
            .retain(|link| link.at[1] as usize <= range.start || link.at[0] as usize >= range.end);
        for link in &mut self.links {
            if link.at[0] as usize >= range.end {
                link.at = link.at.map(moved);
            }
        }
    }
}

/// A name in a signature that stands for another item: usually a type,
/// documented or not.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignatureLink {
    /// Its byte offsets in the signature as shown ([`Signature::text`], if
    /// it has one), the end exclusive.
    pub at: [u32; 2],
    /// The full path of what it stands for; an extractor whose modules
    /// name what they import may leave that to the resolution of its
    /// re-exports. One with arguments
    /// (`Vec<bool>`) stands for the item without them if it has none of
    /// its own.
    pub target: Vec<String>,
    /// The role it is looked up as, without its domain: `type`.
    pub role: String,
}

/// A run of doc comment text and the bytes of the source file it was
/// taken from: `[start, end)` in each, end exclusive. Where the two runs
/// have the same length, each byte maps to its own; else (a placeholder
/// standing for a longer construct) the whole run maps to the whole
/// construct.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocSpan {
    /// Byte offsets in the doc comment text.
    pub text: [u32; 2],
    /// Byte offsets in the source file.
    pub source: [u32; 2],
}

/// A map for `docs` whose lines start at `line_starts` in the source, each
/// line taken whole: one pair per line, of the line's length (a trailing
/// `\r` left out). Lines past `line_starts` are not mapped.
pub fn docs_map_of_lines(docs: &str, line_starts: &[u32]) -> Vec<DocSpan> {
    let mut out = Vec::new();
    let mut at = 0usize;
    for (line, &start) in docs.split('\n').zip(line_starts) {
        let len = line.strip_suffix('\r').unwrap_or(line).len();
        if let (Ok(t), Ok(n)) = (u32::try_from(at), u32::try_from(len)) {
            out.push(DocSpan {
                text: [t, t + n],
                source: [start, start + n],
            });
        }
        at += line.len() + 1;
    }
    out
}

/// The placeholder for node `i` in a doc comment: private-use characters
/// every markup parser keeps as text.
pub fn placeholder(i: usize) -> String {
    format!("\u{E000}{i}\u{E001}")
}

/// A node a doc comment's placeholder stands for, in no markup: what the
/// language's comment construct means.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum DocNode {
    /// A reference to an item, resolved as a role written by hand; or, as
    /// `ref` of the domain `std`, to a label.
    Role {
        /// The domain: `ts`, `rs`, `cpp`.
        domain: String,
        /// The role: `obj`.
        role: String,
        /// The target, as written.
        target: String,
        /// The text shown, if the construct gives one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
    },
    /// What may be a reference: a name in the text, as `run()` in a Doxygen
    /// comment. It links to the item it names from where it is written (in
    /// a scope around it, not by the end of its name), and is the text as
    /// written if there is none.
    Mention {
        /// The domain: `cpp`.
        domain: String,
        /// The name. With `()`, it is that of something callable.
        target: String,
        /// The path of the item it was written for, if the doc comment is
        /// a copy of that item's.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scope: Option<Vec<String>>,
    },
    /// A link to a URL.
    Link {
        /// Where it goes.
        url: String,
        /// The text shown, if the construct gives one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
    },
    /// A block of code.
    CodeBlock {
        /// Its language. Without one it is code in the API's; `text` is for
        /// what is not code.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        language: Option<String>,
        /// The code.
        code: String,
    },
    /// Strong text.
    Strong {
        /// The text.
        text: String,
    },
    /// Emphasized text.
    Emphasis {
        /// The text.
        text: String,
    },
    /// Inline code.
    InlineCode {
        /// The code.
        text: String,
    },
    /// A paragraph of plain text (a re-export note).
    Paragraph {
        /// The text.
        text: String,
    },
}

impl DocNode {
    /// Whether it is a block (it replaces the paragraph its placeholder
    /// stands alone in) rather than inline.
    pub fn is_block(&self) -> bool {
        matches!(self, Self::CodeBlock { .. } | Self::Paragraph { .. })
    }
}

/// A [`DocNode`] and the construct's text as written (`{@link Foo}`),
/// for where the node cannot go.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordedNode {
    /// The node.
    pub node: DocNode,
    /// The construct as written in the comment.
    pub original: String,
}

/// Something documented: a module, a type, a function, a field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    /// What it is.
    pub kind: ItemKind,
    /// The language's construct it is, where the extractor knows one
    /// finer than its kind (`class-method` for a `Method`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub construct: Option<String>,
    /// The domain it belongs to, on a top-level item of a plugin hosting
    /// several languages (`c`, `cpp`); none means the plugin's first.
    /// Members are their parent's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    /// Its qualified name, outermost first: `["pkg", "mod", "Class",
    /// "method"]`. The last part is its own name.
    pub path: Vec<String>,
    /// Its signature, for callables and generic types.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<Signature>,
    /// The type of a field, property, constant, variable or alias (for an
    /// alias, what it stands for), as written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ty: Option<String>,
    /// The value of a constant or variant, as written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// Types it extends or implements, as written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bases: Vec<String>,
    /// Who can use it.
    #[serde(default, skip_serializing_if = "is_default")]
    pub visibility: Visibility,
    /// Its doc comment, comment markers removed, in the language's doc
    /// markup.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub docs: Option<String>,
    /// The overloads of a callable, in source order, each with what is its
    /// own: the signature, the doc comment and where that comes from,
    /// groups, deprecation and place. Then `signature` is not shown, and
    /// `docs`, if there are any, introduce them all. Their kind and path
    /// are this item's, whatever they say. See [`Item::add_overload`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overloads: Vec<Item>,
    /// The doc comments of its other declarations, when it is one item
    /// declared several times (a merged interface) and `docs` is only
    /// one's. They are not shown; their group tags count as its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub merged_docs: Vec<String>,
    /// The groups the source puts it in by other than its doc comments'
    /// tags, such as the lines around it (Doxygen's `@{` and `@}`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<String>,
    /// The file `docs` comes from, if that is not `location`'s: the comment
    /// of a method it overrides, for one. Its syntax is that file's,
    /// or that of `location`'s if the settings do not name that file. See
    /// [`Item::file_of_docs`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub docs_file: Option<String>,
    /// Where `docs` comes from in its file: pairs of a run of `docs` and the bytes of the file it was taken from (see
    /// [`DocSpan`]), sorted and not overlapping. Empty when unknown;
    /// findings in the doc comment are then not reported.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub docs_map: Vec<DocSpan>,
    /// The nodes the placeholders in `docs` stand for: the language's own
    /// comment constructs no markup parses (a `{@link}`, an intra-doc
    /// link, a Doxygen `\code` block). Index `i` is the node of
    /// [`placeholder`]`(i)`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub docs_nodes: Vec<RecordedNode>,
    /// Why the source itself marks it deprecated (an attribute, not its
    /// doc comment), in the doc markup; empty if it gives no reason.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deprecated: Option<String>,
    /// Sections the extractor adds after its doc comment, such as the
    /// traits a type implements: titles and texts in the doc markup, which
    /// may hold placeholders too. Their titles are not headings.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<(String, String)>,
    /// Where it is defined.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<Location>,
    /// For a re-export, the qualified name of the item it re-exports.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reexport_of: Option<Vec<String>>,
    /// Language-specific facts (decorators, attributes, `abstract`),
    /// shown as they are.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, String>,
    /// Items inside it, in source order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<Item>,
}

impl Item {
    /// An item of `kind` at `path`, with nothing else known yet.
    pub fn new(kind: ItemKind, path: Vec<String>) -> Self {
        Self {
            kind,
            construct: None,
            domain: None,
            path,
            signature: None,
            ty: None,
            value: None,
            bases: Vec::new(),
            visibility: Visibility::Public,
            docs: None,
            overloads: Vec::new(),
            merged_docs: Vec::new(),
            groups: Vec::new(),
            deprecated: None,
            sections: Vec::new(),
            docs_file: None,
            docs_map: Vec::new(),
            docs_nodes: Vec::new(),
            location: None,
            reexport_of: None,
            extra: BTreeMap::new(),
            members: Vec::new(),
        }
    }

    /// Makes `other` one more overload of this item, which becomes the
    /// first one itself if it has none yet: what introduces them all is
    /// for the caller to put in `docs` after. An `other` with overloads
    /// gives those, and its introduction if this item has none. The item
    /// is public if one of them is.
    pub fn add_overload(&mut self, other: Item) {
        if self.overloads.is_empty() {
            let first = Item {
                signature: self.signature.take(),
                docs: self.docs.take(),
                docs_file: self.docs_file.take(),
                docs_map: std::mem::take(&mut self.docs_map),
                docs_nodes: std::mem::take(&mut self.docs_nodes),
                groups: std::mem::take(&mut self.groups),
                deprecated: self.deprecated.take(),
                sections: std::mem::take(&mut self.sections),
                location: self.location.clone(),
                visibility: self.visibility,
                ..Item::new(self.kind.clone(), self.path.clone())
            };
            self.overloads.push(first);
        }
        if other.visibility == Visibility::Public {
            self.visibility = Visibility::Public;
        }
        if other.overloads.is_empty() {
            self.overloads.push(other);
            return;
        }
        let file = other.file_of_docs().map(str::to_owned);
        self.overloads.extend(other.overloads);
        self.groups.extend(other.groups);
        self.merged_docs.extend(other.merged_docs);
        self.sections.extend(other.sections);
        self.deprecated = self.deprecated.take().or(other.deprecated);
        if self.docs.is_none() && other.docs.is_some() {
            // Its places are in its own file.
            let is_same = file.as_ref() == self.location.as_ref().map(|l| &l.file);
            self.docs_file = file.filter(|_| !is_same);
            if is_same || self.docs_file.is_some() {
                self.docs_map = other.docs_map;
            }
            self.docs = other.docs;
            self.docs_nodes = other.docs_nodes;
        } else {
            self.merged_docs.extend(other.docs);
        }
    }

    /// Keeps the doc comments of `other`, another declaration of this item
    /// that is not documented on its own, for their group tags, and its
    /// groups.
    pub fn add_merged_docs(&mut self, other: Item) {
        self.merged_docs.extend(other.docs);
        self.merged_docs.extend(other.merged_docs);
        self.groups.extend(other.groups);
    }

    /// The file its doc comment comes from, if known.
    pub fn file_of_docs(&self) -> Option<&str> {
        let own = || self.location.as_ref().map(|l| l.file.as_str());
        self.docs_file.as_deref().or_else(own)
    }

    /// What has a doc comment of its own: the item, then its overloads.
    pub fn declarations(&self) -> impl Iterator<Item = &Item> {
        std::iter::once(self).chain(&self.overloads)
    }

    /// Its own name: the last part of its path.
    pub fn name(&self) -> &str {
        self.path.last().map_or("", String::as_str)
    }

    /// Its qualified name, joined with `separator` (`.` or `::`).
    pub fn qualified(&self, separator: &str) -> String {
        self.path.join(separator)
    }

    /// This item and everything inside it, depth first, parents first.
    pub fn walk(&self) -> Vec<&Item> {
        let mut out = vec![self];
        for member in &self.members {
            out.extend(member.walk());
        }
        out
    }

    /// Drops members `keep` says no to, at every depth, and overloads of
    /// theirs: one left without any goes too.
    pub fn retain(&mut self, keep: &impl Fn(&Item) -> bool) {
        retain(&mut self.members, keep);
    }
}

/// Drops those of `items` that `keep` says no to, as [`Item::retain`] does
/// members.
pub fn retain(items: &mut Vec<Item>, keep: &impl Fn(&Item) -> bool) {
    items.retain_mut(|item| {
        let overloaded = !item.overloads.is_empty();
        item.overloads.retain(|o| keep(o));
        if !keep(item) || overloaded && item.overloads.is_empty() {
            return false;
        }
        item.retain(keep);
        true
    });
}

#[cfg(test)]
mod doc_node_tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn doc_node_round_trips_through_json() {
        let node = DocNode::Role {
            domain: "ts".into(),
            role: "obj".into(),
            target: "Foo".into(),
            title: None,
        };
        let json = serde_json::to_value(&node).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"kind": "role", "domain": "ts", "role": "obj", "target": "Foo"})
        );
        assert_eq!(serde_json::from_value::<DocNode>(json).unwrap(), node);
        for node in [
            DocNode::Link {
                url: "https://x".into(),
                title: Some("x".into()),
            },
            DocNode::Mention {
                domain: "cpp".into(),
                target: "run()".into(),
                scope: Some(vec!["A".into()]),
            },
            DocNode::CodeBlock {
                language: Some("c".into()),
                code: "int x;".into(),
            },
            DocNode::Strong { text: "s".into() },
            DocNode::Emphasis { text: "e".into() },
            DocNode::InlineCode { text: "c".into() },
            DocNode::Paragraph { text: "p".into() },
        ] {
            let json = serde_json::to_value(&node).unwrap();
            assert_eq!(serde_json::from_value::<DocNode>(json).unwrap(), node);
        }
        assert_eq!(
            serde_json::to_value(DocNode::Strong { text: "s".into() }).unwrap(),
            serde_json::json!({"kind": "strong", "text": "s"})
        );
    }

    #[test]
    fn placeholder_names_its_index() {
        assert_eq!(placeholder(12), "\u{E000}12\u{E001}");
    }

    #[test]
    fn block_nodes() {
        assert!(DocNode::Paragraph { text: "x".into() }.is_block());
        assert!(!DocNode::Strong { text: "x".into() }.is_block());
    }

    #[test]
    fn map_of_lines_pairs_each_line() {
        assert_eq!(
            docs_map_of_lines("ab\ncde", &[10, 20]),
            [
                DocSpan {
                    text: [0, 2],
                    source: [10, 12]
                },
                DocSpan {
                    text: [3, 6],
                    source: [20, 23]
                },
            ]
        );
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn objtypes_follow_sphinx_per_domain() {
        let cases = [
            (ItemKind::Function, "py", "function"),
            (ItemKind::Method, "py", "method"),
            (ItemKind::Field, "py", "attribute"),
            (ItemKind::Constant, "py", "data"),
            (ItemKind::Method, "cpp", "function"),
            (ItemKind::Struct, "cpp", "class"),
            (ItemKind::Struct, "c", "struct"),
            (ItemKind::Variant, "c", "enumerator"),
            (ItemKind::Field, "c", "member"),
            (ItemKind::TypeAlias, "cpp", "type"),
            (ItemKind::Other("concept".into()), "cpp", "concept"),
        ];
        for (kind, domain, objtype) in cases {
            assert_eq!(kind.objtype(domain), objtype, "{kind:?} in {domain}");
        }
    }

    fn path(s: &str) -> Vec<String> {
        s.split('.').map(str::to_owned).collect()
    }

    #[test]
    fn replaced_text_moves_links() {
        let link = |at: [u32; 2]| SignatureLink {
            at,
            ..SignatureLink::default()
        };
        let mut signature = Signature {
            text: Some("A f(B b)".into()),
            links: vec![link([0, 1]), link([2, 3]), link([4, 5])],
            ..Signature::default()
        };
        signature.replace(2..3, "solve");
        assert_eq!(signature.text.as_deref(), Some("A solve(B b)"));
        assert_eq!(signature.links, [link([0, 1]), link([8, 9])]);
        signature.replace(2..7, "g");
        assert_eq!(signature.text.as_deref(), Some("A g(B b)"));
        assert_eq!(signature.links, [link([0, 1]), link([4, 5])]);
    }

    #[test]
    fn items_serialize_compactly() {
        let mut item = Item::new(ItemKind::Function, path("pkg.f"));
        item.signature = Some(Signature {
            params: vec![Param {
                name: "x".into(),
                ty: Some("int".into()),
                ..Param::default()
            }],
            returns: Some("str".into()),
            ..Signature::default()
        });
        let json = serde_json::to_value(&item).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "kind": "function",
                "path": ["pkg", "f"],
                "signature": {"params": [{"name": "x", "ty": "int"}], "returns": "str"},
            })
        );
        assert_eq!(serde_json::from_value::<Item>(json).unwrap(), item);
        let other: ItemKind =
            serde_json::from_value(serde_json::json!({"other": "decorator"})).unwrap();
        assert_eq!(other.label(), "decorator");
    }

    #[test]
    fn overloads_are_added() {
        let one = |docs: &str| Item {
            docs: Some(docs.to_owned()),
            signature: Some(Signature::default()),
            ..Item::new(ItemKind::Function, path("m.f"))
        };
        let mut item = one("One.");
        item.add_overload(one("Two."));
        let mut more = one("Three.");
        more.add_overload(one("Four."));
        item.add_overload(more);
        assert!(item.docs.is_none() && item.signature.is_none());
        let docs: Vec<_> = item
            .declarations()
            .filter_map(|i| i.docs.as_deref())
            .collect();
        assert_eq!(docs, ["One.", "Two.", "Three.", "Four."]);
        // An introduction is kept, and only the first is shown.
        for (docs, shown) in [("Intro.", "Intro."), ("Later.", "Intro.")] {
            let mut other = one("More.");
            other.visibility = Visibility::Private;
            other.add_overload(one("Yet more."));
            assert_eq!(other.visibility, Visibility::Public);
            other.docs = Some(docs.to_owned());
            item.add_overload(other);
            assert_eq!(item.docs.as_deref(), Some(shown));
        }
        assert_eq!(item.merged_docs, ["Later."]);
        assert_eq!(item.overloads.len(), 8);
    }

    #[test]
    fn an_introduction_keeps_its_file() {
        let at = |file: &str| Item {
            docs: Some("D.".to_owned()),
            docs_map: docs_map_of_lines("D.", &[7]),
            location: Some(Location {
                file: file.to_owned(),
                line: None,
            }),
            ..Item::new(ItemKind::Function, path("m.f"))
        };
        let introduced = |file: &str, docs_file: Option<&str>| {
            let mut other = at(file);
            other.add_overload(at(file));
            other.docs = Some("Intro.".to_owned());
            other.docs_file = docs_file.map(str::to_owned);
            let mut item = at("a.h");
            item.add_overload(other);
            assert_eq!(item.docs.as_deref(), Some("Intro."));
            item
        };
        assert_eq!(introduced("a.h", None).docs_file, None);
        assert_eq!(introduced("b.h", None).file_of_docs(), Some("b.h"));
        assert_eq!(introduced("b.h", Some("c.h")).file_of_docs(), Some("c.h"));
        assert_eq!(introduced("b.h", Some("a.h")).docs_file, None);
        // Nothing was taken: what a caller writes then is the item's.
        let mut other = at("b.h");
        other.add_overload(at("b.h"));
        let mut item = at("a.h");
        item.add_overload(other);
        assert_eq!(item.file_of_docs(), Some("a.h"));
        // Each overload has its own.
        let mut item = at("a.h");
        item.docs_file = Some("c.h".to_owned());
        item.add_overload(at("b.h"));
        let files: Vec<_> = item.overloads.iter().map(Item::file_of_docs).collect();
        assert_eq!(files, [Some("c.h"), Some("b.h")]);
        assert_eq!(item.docs_file, None);
    }

    #[test]
    fn walking_and_filtering() {
        let mut module = Item::new(ItemKind::Module, path("m"));
        let mut class = Item::new(ItemKind::Class, path("m.C"));
        let mut private = Item::new(ItemKind::Method, path("m.C._p"));
        private.visibility = Visibility::Private;
        class.members.push(private);
        class
            .members
            .push(Item::new(ItemKind::Method, path("m.C.p")));
        module.members.push(class);
        let names: Vec<_> = module.walk().iter().map(|i| i.qualified(".")).collect();
        assert_eq!(names, ["m", "m.C", "m.C._p", "m.C.p"]);
        module.retain(&|i| i.visibility == Visibility::Public);
        assert_eq!(module.walk().len(), 3);
        assert_eq!(module.members[0].name(), "C");
    }
}
