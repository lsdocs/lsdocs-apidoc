//! What the modules of a project export of each other: for extractors that
//! read modules on their own (Python, TypeScript).

use std::collections::{BTreeMap, BTreeSet};

use lsdocs_apidoc::{Item, ItemKind, Location, Signature, Visibility};

/// A module an extractor read.
#[derive(Debug, Clone)]
pub struct Module {
    /// The module, with the items it defines itself as members.
    pub item: Item,
    /// Whether it is documented itself. Another one is only read for what
    /// documented ones export of it.
    pub documented: bool,
    /// What it takes from other modules, in source order.
    pub imports: Vec<Import>,
}

/// Something a module takes from another one.
#[derive(Debug, Clone)]
pub struct Import {
    /// The name it has in the module; `None` for everything the other
    /// module exports, by the names it has there.
    pub name: Option<String>,
    /// The path of the other module.
    pub from: Vec<String>,
    /// The other module, as a re-export names it: `./shapes`.
    pub written: String,
    /// The item's name there; `None` for the module itself (or, without a
    /// name, everything in it).
    pub item: Option<String>,
    /// Whether the module exports it, or only uses it.
    pub exported: bool,
    /// Where it is written.
    pub location: Option<Location>,
}

/// How a language names and shows what is re-exported.
pub trait Reexports {
    /// The re-export of `item` (of the whole module, if `None`) of `module`
    /// ([`Import::written`]) as `name`, as the source would write it.
    fn text(&self, name: &str, module: &str, item: Option<&str>) -> String;

    /// Gives `item` the name `name` where its signature shows it, before it
    /// is moved to where it is exported so.
    fn rename(&self, _item: &mut Item, _name: &str) {}

    /// Makes `item`, moved to where it is exported, with its new path, what
    /// is shown there. It may be a module.
    fn moved(&self, _item: &mut Item) {}

    /// The visibility `item`, not public where it is defined, has when a
    /// module exports it as `name`.
    fn visibility(&self, item: &Item, name: &str) -> Visibility;

    /// Whether everything a module exports includes `name`.
    fn in_all(&self, _name: &str) -> bool {
        true
    }
}

/// What a name in a module is.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Found {
    /// The items of that name of a module: its number, and the name.
    Item(usize, String),
    Module(usize),
    /// Something of a module that was not read.
    Elsewhere(Vec<String>),
}

/// Adds to each documented module of `modules` what it exports of others:
/// a re-export ([`Item::reexport_of`]) of an item that is public where it is
/// defined, and otherwise the item itself, by the name it has here. An item
/// several modules export so is in the one with the shortest path, and a
/// re-export in the others.
///
/// `read` reads the module at a path that is not one of `modules`, if there
/// is one and it is not documented itself. It is asked for those that
/// others export something of, and those they have it from; they are added
/// to `modules`.
pub fn resolve(
    modules: &mut Vec<Module>,
    language: &impl Reexports,
    read: &mut dyn FnMut(&[String]) -> Option<Module>,
) {
    read_others(modules, read);
    let mut by_path = BTreeMap::new();
    for (i, module) in modules.iter().enumerate() {
        by_path.entry(module.item.path.clone()).or_insert(i);
    }
    let mut order: Vec<usize> = (0..modules.len())
        .filter(|&i| modules[i].documented)
        .collect();
    order.sort_by_key(|&i| {
        let path = &modules[i].item.path;
        (path.len(), path.iter().map(String::len).sum::<usize>())
    });
    let mut resolver = Resolver {
        modules,
        by_path,
        language,
        moved: BTreeMap::new(),
    };
    let mut added = Vec::new();
    for i in order {
        let path = resolver.modules[i].item.path.clone();
        added.push((i, resolver.exports(i, &path, &mut vec![i])));
    }
    for (i, items) in added {
        modules[i].item.members.extend(items);
    }
}

/// Adds to `modules` those `read` has, for what is exported of them.
fn read_others(modules: &mut Vec<Module>, read: &mut dyn FnMut(&[String]) -> Option<Module>) {
    let mut numbers: BTreeMap<Vec<String>, Option<usize>> = BTreeMap::new();
    for (i, module) in modules.iter().enumerate() {
        numbers.entry(module.item.path.clone()).or_insert(Some(i));
    }
    // What is looked for in which module; all it exports, if nothing.
    let of = |import: &Import| (import.from.clone(), import.item.clone());
    let mut wanted: Vec<(Vec<String>, Option<String>)> = modules
        .iter()
        .flat_map(|m| m.imports.iter().filter(|i| i.exported).map(of))
        .collect();
    let mut seen = BTreeSet::new();
    while let Some((path, name)) = wanted.pop() {
        if !seen.insert((path.clone(), name.clone())) {
            continue;
        }
        if let Some(name) = &name {
            // `from . import _impl`: a module of the package.
            let mut module = path.clone();
            module.push(name.clone());
            wanted.push((module, None));
        }
        let number = *numbers.entry(path.clone()).or_insert_with(|| {
            let module = read(&path)?;
            modules.push(module);
            Some(modules.len() - 1)
        });
        let Some(module) = number.map(|i| &modules[i]) else {
            continue;
        };
        match name {
            Some(name) if module.item.members.iter().any(|m| m.name() == name) => {}
            Some(name) => {
                for import in &module.imports {
                    match &import.name {
                        Some(own) if *own == name => wanted.push(of(import)),
                        Some(_) => {}
                        None => wanted.push((import.from.clone(), Some(name.clone()))),
                    }
                }
            }
            None => wanted.extend(module.imports.iter().filter(|i| i.exported).map(of)),
        }
    }
}

struct Resolver<'m, L> {
    modules: &'m [Module],
    by_path: BTreeMap<Vec<String>, usize>,
    language: &'m L,
    /// Where the items that are not public where they are defined are.
    moved: BTreeMap<Found, Vec<String>>,
}

impl<L: Reexports> Resolver<'_, L> {
    /// What the module `i`, shown at `path`, exports of others. `nesting`
    /// is the modules shown in each other around it.
    fn exports(&mut self, i: usize, path: &[String], nesting: &mut Vec<usize>) -> Vec<Item> {
        let mut out = Vec::new();
        for (name, import) in self.names(i, &mut BTreeSet::new()) {
            let Some(import) = import else {
                continue; // Its own.
            };
            let Some(found) = self.find(i, &name, &mut BTreeSet::new()) else {
                continue;
            };
            let mut full = path.to_vec();
            full.push(name.clone());
            let reexport = |of: Vec<String>| {
                let mut item = Item::new(ItemKind::Other("re-export".into()), full.clone());
                item.location.clone_from(&import.location);
                item.signature = Some(Signature {
                    text: Some(self.language.text(
                        &name,
                        &import.written,
                        // Of everything, by its name.
                        match import.name {
                            Some(_) => import.item.as_deref(),
                            None => Some(&name),
                        },
                    )),
                    ..Signature::default()
                });
                item.reexport_of = Some(of);
                item
            };
            match &found {
                // Not a name in a circle of them.
                Found::Elsewhere(of) if *of == full => {}
                Found::Elsewhere(of) => out.push(reexport(of.clone())),
                Found::Module(m) => {
                    let module = &self.modules[*m];
                    if module.documented {
                        // A module in its package is there already.
                        if module.item.path != full {
                            out.push(reexport(module.item.path.clone()));
                        }
                    } else if let Some(at) = self.moved.get(&found) {
                        out.push(reexport(at.clone()));
                    } else if !nesting.contains(m) {
                        self.moved.insert(found.clone(), full.clone());
                        let mut item = module.item.clone();
                        let depth = item.path.len();
                        self.language.rename(&mut item, &name);
                        rebase(&mut item, depth, &full);
                        nesting.push(*m);
                        let members = self.exports(*m, &full, nesting);
                        nesting.pop();
                        item.members.extend(members);
                        self.language.moved(&mut item);
                        out.push(item);
                    }
                }
                Found::Item(m, own) => {
                    let module = &self.modules[*m];
                    // Those of one name are one to its importers.
                    let items: Vec<&Item> = module
                        .item
                        .members
                        .iter()
                        .filter(|item| item.name() == own)
                        .collect();
                    let public = items.iter().find(|i| i.visibility == Visibility::Public);
                    if let (true, Some(item)) = (module.documented, public) {
                        out.push(reexport(item.path.clone()));
                        continue;
                    }
                    if let Some(at) = self.moved.get(&found) {
                        out.push(reexport(at.clone()));
                        continue;
                    }
                    let mut any = false;
                    for item in items {
                        let mut item = item.clone();
                        if item.visibility != Visibility::Public {
                            item.visibility = self.language.visibility(&item, &name);
                            if module.documented && item.visibility != Visibility::Public {
                                continue; // Where it is defined.
                            }
                        }
                        any = true;
                        let depth = item.path.len();
                        if *own != name {
                            self.language.rename(&mut item, &name);
                        }
                        rebase(&mut item, depth, &full);
                        self.language.moved(&mut item);
                        out.push(item);
                    }
                    if any {
                        self.moved.insert(found, full.clone());
                    }
                }
            }
        }
        out
    }

    /// The names the module `i` exports, each once, with the import it is
    /// by if it is not its own.
    fn names(&self, i: usize, seen: &mut BTreeSet<usize>) -> Vec<(String, Option<Import>)> {
        let mut out: Vec<(String, Option<Import>)> = Vec::new();
        if !seen.insert(i) {
            return out;
        }
        let module = &self.modules[i];
        let mut known = BTreeSet::new();
        for item in &module.item.members {
            // Its own hides an import, exported or not.
            if known.insert(item.name().to_owned()) && item.visibility == Visibility::Public {
                out.push((item.name().to_owned(), None));
            }
        }
        for import in module.imports.iter().filter(|i| i.exported) {
            if let Some(name) = &import.name
                && known.insert(name.clone())
            {
                out.push((name.clone(), Some(import.clone())));
            }
        }
        for import in module
            .imports
            .iter()
            .filter(|i| i.exported && i.name.is_none())
        {
            let Some(&from) = self.by_path.get(&import.from) else {
                continue;
            };
            for (name, _) in self.names(from, seen) {
                if self.language.in_all(&name) && known.insert(name.clone()) {
                    out.push((name, Some(import.clone())));
                }
            }
        }
        out
    }

    /// What `import`, of one thing, takes.
    fn imported(&self, import: &Import, seen: &mut BTreeSet<(usize, String)>) -> Found {
        let from = self.by_path.get(&import.from);
        let Some(item) = &import.item else {
            return match from {
                Some(&from) => Found::Module(from),
                None => Found::Elsewhere(import.from.clone()),
            };
        };
        if let Some(&from) = from
            && let Some(found) = self.find(from, item, seen)
        {
            return found;
        }
        // `from . import shapes`: a module of the package.
        let mut full = import.from.clone();
        full.push(item.clone());
        match self.by_path.get(&full) {
            Some(&module) => Found::Module(module),
            None => Found::Elsewhere(full),
        }
    }

    /// What `name` is in the module `i`.
    fn find(&self, i: usize, name: &str, seen: &mut BTreeSet<(usize, String)>) -> Option<Found> {
        if !seen.insert((i, name.to_owned())) {
            return None;
        }
        let module = &self.modules[i];
        if module.item.members.iter().any(|m| m.name() == name) {
            return Some(Found::Item(i, name.to_owned()));
        }
        // The last one written, but rather one that is known: an import may
        // be there for when another fails.
        let mut elsewhere = None;
        for import in module
            .imports
            .iter()
            .rev()
            .filter(|i| i.name.as_deref() == Some(name))
        {
            match self.imported(import, seen) {
                Found::Elsewhere(path) => elsewhere = elsewhere.or(Some(Found::Elsewhere(path))),
                found => return Some(found),
            }
        }
        if elsewhere.is_some() {
            return elsewhere;
        }
        module
            .imports
            .iter()
            .filter(|i| i.name.is_none())
            .filter_map(|import| self.by_path.get(&import.from))
            .find_map(|&from| self.find(from, name, seen))
    }
}

/// Puts `item`, whose path is `depth` long, and what it holds at `path`.
fn rebase(item: &mut Item, depth: usize, path: &[String]) {
    let mut full = path.to_vec();
    full.extend(item.path.iter().skip(depth).cloned());
    item.path = full;
    for member in &mut item.members {
        rebase(member, depth, path);
    }
}
