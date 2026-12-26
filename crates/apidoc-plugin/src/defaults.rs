//! What the auto directives do unless told otherwise: the setting
//! `auto_directive_defaults`.

use lsdocs_apidoc::DocStyle;
use serde_json::{Map, Value};

use crate::syntax::style_named;
use crate::{Family, Options, family};

/// The options the setting sets, for messages.
const OPTIONS: &str = "`no-members`, `with-summary`, `no-text`, `dialect-preset`";

/// The defaults of a domain's auto directives; `None` for what is not set.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct AutoDefaults {
    pub no_members: Option<bool>,
    pub with_summary: Option<bool>,
    pub no_text: Option<bool>,
    pub preset: Option<DocStyle>,
}

impl AutoDefaults {
    /// Those of `domain` in `options`: each its own, else that of all.
    /// What is wrong is left out: [`check`] told of it.
    pub fn of(options: &Options, domain: &str) -> Self {
        let table = &options.auto_directive_defaults;
        let all = Self::read(table);
        let own = table.get(domain).and_then(Value::as_object);
        let own = own.map(Self::read).unwrap_or_default();
        Self {
            no_members: own.no_members.or(all.no_members),
            with_summary: own.with_summary.or(all.with_summary),
            no_text: own.no_text.or(all.no_text),
            preset: own.preset.or(all.preset),
        }
    }

    fn read(table: &Map<String, Value>) -> Self {
        let preset = table.get("dialect-preset").and_then(Value::as_str);
        Self {
            no_members: table.get("no-members").and_then(Value::as_bool),
            with_summary: table.get("with-summary").and_then(Value::as_bool),
            no_text: table.get("no-text").and_then(Value::as_bool),
            preset: preset.and_then(|name| style_named(name).ok()),
        }
    }
}

/// Checks the setting, when it is loaded: it holds the options it may set,
/// and tables of them named by `family`'s domains.
pub(crate) fn check<F: Family>(family: &F, options: &Options) -> Result<(), String> {
    let place = "auto_directive_defaults";
    let domains = family::domains(family);
    for (key, value) in &options.auto_directive_defaults {
        if !domains.contains(&key.as_str()) {
            let or = format!(", or a table for a domain: {}", family::quoted(&domains));
            check_option(place, key, value, &or)?;
            continue;
        }
        let Value::Object(own) = value else {
            return Err(format!("`{place}`: `{key}` must be a table, not `{value}`"));
        };
        for (option, value) in own {
            check_option(&format!("{place}.{key}"), option, value, "")?;
        }
    }
    Ok(())
}

/// Checks the option `key` of the table `place`; `or` is what else than
/// options the table may hold.
fn check_option(place: &str, key: &str, value: &Value, or: &str) -> Result<(), String> {
    match (key, value) {
        ("no-members" | "with-summary" | "no-text", Value::Bool(_)) => Ok(()),
        ("no-members" | "with-summary" | "no-text", _) => Err(format!(
            "`{place}`: `{key}` must be `true` or `false`, not `{value}`"
        )),
        ("dialect-preset", Value::String(name)) => style_named(name)
            .map(|_| ())
            .map_err(|unknown| format!("`{place}`: unknown `{key}` {unknown}")),
        ("dialect-preset", _) => Err(format!("`{place}`: `{key}` must be a name, not `{value}`")),
        _ => Err(format!(
            "`{place}`: unknown option `{key}` (one of {OPTIONS}{or})"
        )),
    }
}
