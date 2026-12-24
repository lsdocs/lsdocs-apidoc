//! Language families: one plugin hosting several languages that live
//! together in source (C and C++), with one extraction, one set of hooks
//! and one index, so a domain's references fall back to another's inside
//! the plugin.

use std::path::Path;

use lsdocs_plugin_sdk::config::Kind;
use lsdocs_plugin_sdk::protocol::Syntax;
use serde_json::Value;

use crate::{Extracted, Language, Run, syntax};

/// Several languages documented by one plugin, `apidoc-<name>`. One
/// language is a family of one ([`Single`]), which [`crate::plugin`]
/// makes.
pub trait Family: Send + Sync + 'static {
    /// The languages' type: one value per domain.
    type Language: Language;

    /// The plugin's name without `apidoc-` (`clang`), which also names its
    /// collections (`apidoc-clang-index`).
    fn name(&self) -> &str;

    /// One language per domain, in declaration order; the first is the
    /// domain of top-level items that name none.
    fn languages(&self) -> &[Self::Language];

    /// The settings the package reads itself, besides the framework's.
    fn settings(&self) -> &[(&str, Kind)] {
        &[]
    }

    /// Extracts the API of every language at once: top-level items name
    /// their domain ([`lsdocs_apidoc::Item::domain`]). `options` are the
    /// plugin's settings whole: read only the keys the package declares.
    /// As [`Language::extract`]: on a blocking thread, reporting through
    /// `run`.
    fn extract(&self, options: &Value, root: &Path, run: &Run) -> Result<Extracted, String>;

    /// What the extraction depends on besides the plugin's version, its
    /// settings and the files read: by default, every language's
    /// [`Language::cache_key`].
    fn cache_key(&self) -> String {
        self.languages()
            .iter()
            .map(Language::cache_key)
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The other domains `item` is also indexed and linked under, each with
    /// its name there: a C++ function with C linkage is also `c`'s, by its
    /// unqualified name. Its page and anchor stay its own domain's.
    fn also_in(&self, item: &lsdocs_apidoc::Item) -> Vec<(String, Vec<String>)> {
        let _ = item;
        Vec::new()
    }
}

/// One language as a family of its own, named after its domain.
pub struct Single<L>([L; 1]);

impl<L> Single<L> {
    /// The family of `language` alone.
    pub fn new(language: L) -> Self {
        Self([language])
    }
}

impl<L: Language> Family for Single<L> {
    type Language = L;

    fn name(&self) -> &str {
        self.0[0].domain()
    }

    fn languages(&self) -> &[L] {
        &self.0
    }

    fn settings(&self) -> &[(&str, Kind)] {
        self.0[0].settings()
    }

    fn extract(&self, options: &Value, root: &Path, run: &Run) -> Result<Extracted, String> {
        self.0[0].extract(options, root, run)
    }
}

/// The family's domains, in order.
pub(crate) fn domains<F: Family>(family: &F) -> Vec<&str> {
    family.languages().iter().map(|l| l.domain()).collect()
}

/// What is wrong with the family, for a language package's tests: each
/// language's [`crate::Vocabulary::problems`], and fallback domains that
/// are not the family's. Empty when it is sound.
pub fn family_problems<F: Family>(family: &F) -> Vec<String> {
    let domains = domains(family);
    let mut problems = Vec::new();
    for language in family.languages() {
        let domain = language.domain();
        let vocabulary = language.vocabulary();
        for problem in vocabulary.problems() {
            problems.push(format!("{domain}: {problem}"));
        }
        for fallback in &vocabulary.fallback {
            if !domains.contains(&fallback.as_str()) {
                problems.push(format!(
                    "{domain}: the fallback domain `{fallback}` is not one of this plugin's ({})",
                    quoted(&domains)
                ));
            }
        }
    }
    problems
}

/// `a`, `b` as `` `a`, `b` ``.
pub(crate) fn quoted(names: &[&str]) -> String {
    names
        .iter()
        .map(|n| format!("`{n}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The domain whose roles are also unprefixed, from the `primary`
/// setting: a flag in a family of one, a domain name in a family of
/// several (whose domains share role names).
pub(crate) fn primary<F: Family>(family: &F, settings: &Value) -> Result<Option<String>, String> {
    let domains = domains(family);
    match settings.get("primary") {
        None | Some(Value::Null | Value::Bool(false)) => Ok(None),
        Some(Value::Bool(true)) if domains.len() == 1 => Ok(Some(domains[0].to_owned())),
        Some(Value::String(d)) if domains.contains(&d.as_str()) => Ok(Some(d.clone())),
        Some(other) => Err(format!(
            "`primary` must be {}, not `{}`",
            match domains.len() {
                1 => "`true` or `false`".to_owned(),
                _ => format!("one of the domains {}", quoted(&domains)),
            },
            other
                .as_str()
                .map_or_else(|| other.to_string(), str::to_owned)
        )),
    }
}

/// Every language's directives and roles; the unprefixed roles of the
/// `primary` domain too.
pub fn family_syntax<F: Family>(family: &F, primary: Option<&str>) -> Syntax {
    let mut out = Syntax::default();
    for language in family.languages() {
        let one = syntax(language, primary == Some(language.domain()));
        out.directives.extend(one.directives);
        out.roles.extend(one.roles);
    }
    out
}

/// The settings keys of the family: the framework's and the package's
/// own. In a family of several, `primary` names a domain.
pub(crate) fn settings_keys<F: Family>(family: &F) -> Vec<(String, Kind)> {
    let several = family.languages().len() > 1;
    let mut keys: Vec<(String, Kind)> = crate::FRAMEWORK_SETTINGS
        .iter()
        .map(|(k, kind)| match (*k, several) {
            // A domain name; checked by `check_settings`, which lists them.
            ("primary", true) => ((*k).to_owned(), Kind::Any),
            _ => ((*k).to_owned(), *kind),
        })
        .collect();
    keys.extend(
        family
            .settings()
            .iter()
            .map(|(k, kind)| ((*k).to_owned(), *kind)),
    );
    keys
}

/// Checks the settings a family reads beyond their kinds, when they are
/// loaded: `primary` names one of its domains (or is a flag in a family of
/// one), every `doc_style` (plugin-wide or on an entry) is a style, and the
/// patterns of `groups`, the `auto_directive_defaults` and `pages` can be
/// read.
pub(crate) fn check_settings<F: Family>(family: &F, settings: &Value) -> Result<(), String> {
    primary(family, settings)?;
    let options = crate::Options::read(settings).map_err(|e| e.to_string())?;
    crate::groups::Patterns::read(family, &options)?;
    crate::defaults::check(family, &options)?;
    crate::pages::settings::PageSettings::read(family, &options.pages)?;
    for language in family.languages() {
        crate::syntax::read_entries(settings, language.entries_option())?;
    }
    Ok(())
}
