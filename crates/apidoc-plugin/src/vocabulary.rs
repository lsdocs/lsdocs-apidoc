//! A language's documentation vocabulary: the constructs it documents,
//! the roles that refer to them, and the names that stand for others.

use lsdocs_apidoc::{Item, ItemKind};

use crate::Language;

/// Everything a language's domain declares: the framework builds every
/// directive and role from it, and nothing else.
#[derive(Debug, Clone, Default)]
pub struct Vocabulary {
    /// What the language has, each with a describe directive
    /// (`<domain>:<name>`) and, unless [`Construct::no_auto`], an auto
    /// directive (`<domain>:auto-<name>`).
    pub constructs: Vec<Construct>,
    /// The directive that sets the current scope without documenting
    /// anything (`current-module`); `None` where names are global (C).
    pub scope_directive: Option<String>,
    /// The roles that refer to items.
    pub roles: Vec<RoleDecl>,
    /// Other names for directives and roles, each behaving exactly as
    /// the name it stands for.
    pub aliases: Vec<Alias>,
    /// Another domain name meaning this domain (`js` for `ts`).
    pub domain_alias: Option<String>,
    /// The domains references search after this one's, in order
    /// (`["c"]` for `cpp`).
    pub fallback: Vec<String>,
}

/// One construct of a language: `class-method`.
#[derive(Debug, Clone, PartialEq)]
pub struct Construct {
    /// Its name, hyphenated where two words: `class-method`.
    pub name: String,
    /// The kind of item it is.
    pub kind: ItemKind,
    /// The object type of its link targets and inventory entries:
    /// Sphinx's where Sphinx has one (`classmethod`), else the name.
    pub object_type: String,
    /// Whether it has an auto directive.
    pub auto: bool,
    /// How describing one affects the scope of what follows.
    pub scope: ScopeKind,
}

/// How a construct affects scope.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ScopeKind {
    /// Not at all; only the items described inside it are in it.
    #[default]
    None,
    /// It qualifies names: a module or a namespace.
    Names,
    /// It is a page's subject but qualifies no name: a header.
    Page,
}

/// A role and the object types it takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleDecl {
    /// Its name without the domain: `func`.
    pub name: String,
    /// The object types it takes; empty takes any.
    pub takes: Vec<String>,
}

/// Another name for a directive or role.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alias {
    /// The other name, without the domain: `classmethod`.
    pub name: String,
    /// The name it stands for, without the domain: `class-method`.
    pub canonical: String,
    /// Whether it names a directive or a role.
    pub of: AliasOf,
}

/// What an [`Alias`] names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AliasOf {
    /// A directive (a construct's describe or auto directive, or the
    /// scope directive).
    Directive,
    /// A role.
    Role,
}

impl Construct {
    /// A construct with an auto directive and no effect on scope.
    pub fn new(name: &str, kind: ItemKind, object_type: &str) -> Self {
        Self {
            name: name.to_owned(),
            kind,
            object_type: object_type.to_owned(),
            auto: true,
            scope: ScopeKind::None,
        }
    }

    /// With `scope`.
    #[must_use]
    pub fn scope(mut self, scope: ScopeKind) -> Self {
        self.scope = scope;
        self
    }

    /// Without an auto directive.
    #[must_use]
    pub fn no_auto(mut self) -> Self {
        self.auto = false;
        self
    }
}

impl RoleDecl {
    /// A role taking `takes` (empty: any).
    pub fn new(name: &str, takes: &[&str]) -> Self {
        Self {
            name: name.to_owned(),
            takes: takes.iter().map(|t| (*t).to_owned()).collect(),
        }
    }
}

impl Alias {
    /// `name` for the directive `canonical`.
    pub fn directive(name: &str, canonical: &str) -> Self {
        Self {
            name: name.to_owned(),
            canonical: canonical.to_owned(),
            of: AliasOf::Directive,
        }
    }

    /// `name` for the role `canonical`.
    pub fn role(name: &str, canonical: &str) -> Self {
        Self {
            name: name.to_owned(),
            canonical: canonical.to_owned(),
            of: AliasOf::Role,
        }
    }
}

impl Vocabulary {
    /// What is wrong with the vocabulary, for a language package's tests:
    /// names declared twice, and aliases standing for nothing declared
    /// (the framework skips those). Empty when it is sound.
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        for (i, c) in self.constructs.iter().enumerate() {
            if self.constructs[..i].iter().any(|o| o.name == c.name) {
                problems.push(format!("the construct `{}` is declared twice", c.name));
            }
        }
        for (i, r) in self.roles.iter().enumerate() {
            if self.roles[..i].iter().any(|o| o.name == r.name) {
                problems.push(format!("the role `{}` is declared twice", r.name));
            }
        }
        let directive = |name: &str| {
            self.scope_directive.as_deref() == Some(name)
                || self.construct(name).is_some()
                || name
                    .strip_prefix("auto-")
                    .and_then(|n| self.construct(n))
                    .is_some_and(|c| c.auto)
        };
        for alias in &self.aliases {
            let (what, declared) = match alias.of {
                AliasOf::Directive => ("directive", directive(&alias.canonical)),
                AliasOf::Role => ("role", self.roles.iter().any(|r| r.name == alias.canonical)),
            };
            if !declared {
                problems.push(format!(
                    "the {what} alias `{}` stands for `{}`, which is not declared",
                    alias.name, alias.canonical
                ));
            }
        }
        problems
    }

    /// Whether an auto directive takes `item`: whether its construct, or
    /// the first of its kind if it names none, has one.
    pub(crate) fn placeable(&self, item: &Item) -> bool {
        self.construct_of(item).is_none_or(|c| c.auto)
    }

    /// Whether `item` is a page's subject that qualifies no name: a header.
    pub(crate) fn is_page(&self, item: &Item) -> bool {
        self.construct_of(item)
            .is_some_and(|c| c.scope == ScopeKind::Page)
    }

    /// The construct `item` is: its own, or the generic one of its kind.
    pub(crate) fn construct_of(&self, item: &Item) -> Option<&Construct> {
        item.construct
            .as_deref()
            .and_then(|name| self.construct(name))
            .or_else(|| self.constructs.iter().find(|c| c.kind == item.kind))
    }

    /// The construct named `name`.
    pub fn construct(&self, name: &str) -> Option<&Construct> {
        self.constructs.iter().find(|c| c.name == name)
    }

    /// The directive name `name` stands for: its alias's canonical name,
    /// or itself.
    pub fn canonical_directive<'a>(&'a self, name: &'a str) -> &'a str {
        self.aliases
            .iter()
            .find(|a| a.of == AliasOf::Directive && a.name == name)
            .map_or(name, |a| a.canonical.as_str())
    }

    /// The role named `name`, or the one its alias stands for.
    pub fn role(&self, name: &str) -> Option<&RoleDecl> {
        let name = self
            .aliases
            .iter()
            .find(|a| a.of == AliasOf::Role && a.name == name)
            .map_or(name, |a| a.canonical.as_str());
        self.roles.iter().find(|r| r.name == name)
    }

    /// Every role name, aliases included, each with the role it means.
    pub fn role_names(&self) -> Vec<(String, &RoleDecl)> {
        let mut names: Vec<(String, &RoleDecl)> =
            self.roles.iter().map(|r| (r.name.clone(), r)).collect();
        for alias in self.aliases.iter().filter(|a| a.of == AliasOf::Role) {
            if let Some(role) = self.roles.iter().find(|r| r.name == alias.canonical) {
                names.push((alias.name.clone(), role));
            }
        }
        names
    }

    /// The domain names directives and roles are written with: the
    /// domain, then its alias.
    pub fn prefixes(&self, domain: &str) -> Vec<String> {
        std::iter::once(domain.to_owned())
            .chain(self.domain_alias.clone())
            .collect()
    }
}

/// The object type of an item of `kind` that is a `construct` (if known):
/// that construct's; else the first construct of `kind`'s; else Sphinx's
/// object type for `kind` in the language's domain.
pub fn object_type(language: &impl Language, kind: &ItemKind, construct: Option<&str>) -> String {
    language
        .vocabulary()
        .object_type(language.domain(), kind, construct)
}

impl Vocabulary {
    /// [`object_type`] in `domain`, with this vocabulary.
    pub fn object_type(&self, domain: &str, kind: &ItemKind, construct: Option<&str>) -> String {
        construct
            .and_then(|name| self.construct(name))
            .or_else(|| self.constructs.iter().find(|c| &c.kind == kind))
            .map_or_else(
                || kind.objtype(domain).to_owned(),
                |c| c.object_type.clone(),
            )
    }
}
