//! The extracted items as the hooks take them: each in its domain, with
//! the documentation it copies, without those left out.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use lsdocs_apidoc::{Item, Location, Visibility};
use lsdocs_plugin_sdk::protocol::Diagnostic;
use lsdocs_plugin_sdk::{Context, PluginError, PluginResult};

use crate::anchors::Anchors;
use crate::extraction::Extract;
use crate::groups::{self, GroupDocs, Groups};
use crate::items::Items;
use crate::names::{self, Names};
use crate::syntax::{self, FileSyntaxes};
use crate::{Family, Language, Options, copies, family, language_of, render, warning};

/// The items the project documents, and what is known of them.
#[derive(Debug, Default)]
pub(crate) struct Prepared {
    pub items: Items,
    /// The re-exports that are names of an item.
    pub names: Names,
    pub anchors: Anchors,
    /// The doc comment syntax of the files the items are in.
    pub syntax: FileSyntaxes,
    pub groups: Groups,
    /// Problems found.
    pub diagnostics: Vec<Diagnostic>,
}

/// Prepares what was `extracted`.
pub(crate) fn items<F: Family>(
    family: &F,
    options: &Options,
    extracted: &Extract,
    ctx: &Context,
) -> PluginResult<Prepared> {
    let mut diagnostics = Vec::new();
    let mut items = extracted.items.clone();
    let domains = family::domains(family);
    for item in &mut items {
        if item.domain.is_none() {
            item.domain = domains.first().map(|d| (*d).to_owned());
        }
        if let Some(domain) = &item.domain
            && !domains.contains(&domain.as_str())
        {
            diagnostics.push(warning(
                None,
                format!(
                    "{}: its domain `{domain}` is not one of this plugin's ({}); not documented",
                    item.path.join("."),
                    family::quoted(&domains)
                ),
            ));
        }
    }
    diagnostics.extend(copies::expand(family, options, ctx, &mut items)?);
    if !options.private {
        lsdocs_apidoc::retain(&mut items, &|i| i.visibility == Visibility::Public);
    }
    names::set_aside(family, &mut items);
    for item in &mut items {
        name_overloads(item);
    }
    let names = Names::read(family, &items);
    let anchors = Anchors::read(family, &items);
    let syntax = syntaxes(family, options, &items, &extracted.groups, ctx)?;
    let patterns = groups::Patterns::read(family, options).map_err(PluginError::new)?;
    let renderers: Vec<_> = family
        .languages()
        .iter()
        .map(|l| (l.domain(), render::Renderer::new(l, options, &syntax, ctx)))
        .collect();
    let (mut groups, problems) = groups::resolve(
        family,
        &patterns,
        &items,
        &names,
        &anchors,
        |domain, item| {
            renderers
                .iter()
                .find(|(d, _)| *d == domain)
                .map(|(_, renderer)| renderer.groups(item))
                .unwrap_or_default()
        },
    );
    groups.describe(&extracted.groups);
    diagnostics.extend(problems);
    drop(renderers);
    Ok(Prepared {
        items: items.into(),
        names,
        anchors,
        syntax,
        groups,
        diagnostics,
    })
}

/// Gives the overloads of `item` and its members its name and kind.
fn name_overloads(item: &mut Item) {
    for overload in &mut item.overloads {
        overload.kind = item.kind.clone();
        overload.construct.clone_from(&item.construct);
        overload.path.clone_from(&item.path);
    }
    for member in &mut item.members {
        name_overloads(member);
    }
}

/// The doc comment syntax of the files `items` and `groups` are in.
fn syntaxes<F: Family>(
    family: &F,
    options: &Options,
    items: &[Item],
    groups: &[GroupDocs],
    ctx: &Context,
) -> PluginResult<FileSyntaxes> {
    let root = ctx.project().root.as_deref();
    let mut out = FileSyntaxes::default();
    let mut files: Vec<(&str, &Location)> = Vec::new();
    for top in items {
        let Some(domain) = top.domain.as_deref() else {
            continue;
        };
        let declared = top.walk().into_iter().flat_map(Item::declarations);
        let locations = declared.filter_map(|i| i.location.as_ref());
        files.extend(locations.map(|location| (domain, location)));
    }
    for group in groups {
        let domains = match group.domain.as_deref() {
            Some(domain) => vec![domain],
            None => family::domains(family),
        };
        let locations = group.location.iter();
        files.extend(locations.flat_map(|l| domains.iter().map(move |domain| (*domain, l))));
    }
    let mut entries_of = BTreeMap::new();
    for (domain, location) in files {
        let Some(language) = language_of(family, domain) else {
            continue;
        };
        if !entries_of.contains_key(domain) {
            let entries = syntax::read_entries(ctx.settings(), language.entries_option())
                .map_err(PluginError::new)?;
            entries_of.insert(domain, entries);
        }
        let key = syntax::file_key(root, &location.file);
        let files = out.entry(domain.to_owned()).or_default();
        if let Entry::Vacant(place) = files.entry(key) {
            let found = entries_of[domain].syntax_of(language, options, Some(place.key()));
            place.insert(found);
        }
    }
    Ok(out)
}
