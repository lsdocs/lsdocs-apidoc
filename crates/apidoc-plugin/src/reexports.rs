//! What the modules of a project export of each other: for extractors that
//! read modules on their own (Python, TypeScript).

use std::collections::{BTreeMap, BTreeSet};

use lsdocs_apidoc::{Item, ItemKind, Location, Signature, Visibility};

/// A module an extractor read.
#[derive(Debug, Clone)]
pub struct Module {
    /// The module, with the items it defines itself as members.
    pub item: Item,
    /// The item it is where it is imported whole (`export =`), if it is not
    /// itself then.
    pub whole: Option<String>,
    /// The names `*` takes of it, if it lists them; else those
    /// [`Reexports::in_all`] says.
    pub all: Option<BTreeSet<String>>,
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
    /// is moved to where it is exported so ([`Signature::replace`] keeps
    /// its links right).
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

/// The kind of a re-export ([`ItemKind::Other`]).
pub(crate) const KIND: &str = "re-export";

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
/// The links in signatures lead to where the items are then. The target of
/// one that starts with the path of the module it is read in goes on with a
/// name as that module has it: that of one of its items ([`Item::name`]) or
/// of an import, with what is in it (`shapes.Circle`, by `import shapes`).
/// A name the module does not have is a global and loses the module's path,
/// unless it is in a module of this one (`shapes.circle.Circle` in
/// `shapes`). Other targets are full paths.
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
    let resolver = Resolver::new(modules, language);
    let named: Vec<_> = (0..modules.len()).map(|i| resolver.named(i)).collect();
    for (module, named) in modules.iter_mut().zip(named) {
        relink(&mut module.item, &|target| {
            if let Some(path) = named.get(target) {
                target.clone_from(path);
            }
        });
    }
    let mut order: Vec<usize> = (0..modules.len())
        .filter(|&i| modules[i].documented)
        .collect();
    order.sort_by_key(|&i| {
        let path = &modules[i].item.path;
        (path.len(), path.iter().map(String::len).sum::<usize>())
    });
    let mut resolver = Resolver::new(modules, language);
    // Whole modules last: what is exported by its own name too is there.
    let mut slots = Vec::new();
    for i in order {
        let path = resolver.modules[i].item.path.clone();
        slots.push((i, resolver.exports(i, &path)));
    }
    let added: Vec<(usize, Vec<Item>)> = slots
        .into_iter()
        .map(|(i, slots)| (i, resolver.fill(slots, &mut vec![i])))
        .collect();
    let moved: BTreeMap<Vec<String>, Vec<String>> = resolver
        .moved
        .iter()
        .filter_map(|(found, to)| {
            let (m, name) = match found {
                Found::Item(m, name) => (m, Some(name)),
                Found::Module(m) => (m, None),
                Found::Elsewhere(_) => return None,
            };
            let mut from = resolver.modules[*m].item.path.clone();
            from.extend(name.cloned());
            Some((from, to.clone()))
        })
        .collect();
    for (i, items) in added {
        modules[i].item.members.extend(items);
    }
    for module in modules.iter_mut() {
        // To where what they stand for is, itself or with what it is in.
        relink(&mut module.item, &|target| {
            let found = (1..=target.len())
                .rev()
                .find_map(|depth| Some((depth, moved.get(&target[..depth])?)));
            if let Some((depth, to)) = found {
                target.splice(..depth, to.iter().cloned());
            }
        });
    }
}

/// Changes the targets of the links in the signatures of `item` and all it
/// holds.
fn relink(item: &mut Item, change: &dyn Fn(&mut Vec<String>)) {
    for link in item.signature.iter_mut().flat_map(|s| &mut s.links) {
        change(&mut link.target);
    }
    for one in item.overloads.iter_mut().chain(&mut item.members) {
        relink(one, change);
    }
}

/// Adds the targets of the links in the signatures of `item` and all it
/// holds to `out`.
fn targets<'i>(item: &'i Item, out: &mut BTreeSet<&'i Vec<String>>) {
    let links = item.signature.iter().flat_map(|s| &s.links);
    out.extend(links.map(|link| &link.target));
    for one in item.overloads.iter().chain(&item.members) {
        targets(one, out);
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
    let mut linked = false;
    let mut seen = BTreeSet::new();
    loop {
        let Some((path, name)) = wanted.pop() else {
            if linked {
                return;
            }
            // Then what links name, which may be exported by another way.
            linked = true;
            for module in modules.iter() {
                let mut links = BTreeSet::new();
                targets(&module.item, &mut links);
                let names: BTreeSet<&String> = links
                    .into_iter()
                    .filter_map(|target| target.strip_prefix(&module.item.path[..])?.first())
                    .collect();
                let used = |i: &&Import| i.name.as_ref().is_some_and(|n| names.contains(n));
                wanted.extend(module.imports.iter().filter(used).map(of));
            }
            continue;
        };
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
            None => {
                wanted.extend(module.imports.iter().filter(|i| i.exported).map(of));
                if module.whole.is_some() {
                    wanted.push((path, module.whole.clone()));
                }
            }
        }
    }
}

struct Resolver<'m, L> {
    modules: &'m [Module],
    by_path: BTreeMap<Vec<String>, usize>,
    /// The names of the items of each module.
    own: Vec<BTreeSet<&'m str>>,
    /// All names a module has; no other is worth looking for.
    known: BTreeSet<&'m str>,
    language: &'m L,
    /// Where the items that are not public where they are defined are.
    moved: BTreeMap<Found, Vec<String>>,
    /// Those exported that are private all the same.
    private: BTreeSet<Found>,
}

/// What a module exports by a name.
enum Slot {
    Item(Box<Item>),
    /// A module that is not documented itself (its number), by its new
    /// path, and the re-export it is if it is elsewhere already.
    Module(usize, Vec<String>, Box<Item>),
}

impl<'m, L: Reexports> Resolver<'m, L> {
    fn new(modules: &'m [Module], language: &'m L) -> Self {
        let mut by_path = BTreeMap::new();
        for (i, module) in modules.iter().enumerate() {
            by_path.entry(module.item.path.clone()).or_insert(i);
        }
        let own: Vec<BTreeSet<&str>> = modules
            .iter()
            .map(|m| m.item.members.iter().map(Item::name).collect())
            .collect();
        let imported = modules.iter().flat_map(|m| &m.imports);
        let imported = imported.filter_map(|i| i.name.as_deref());
        let known = own.iter().flatten().copied().chain(imported).collect();
        Self {
            modules,
            by_path,
            own,
            known,
            language,
            moved: BTreeMap::new(),
            private: BTreeSet::new(),
        }
    }

    /// The full paths of what the links in the module `i` name as it does.
    fn named(&self, i: usize) -> BTreeMap<Vec<String>, Vec<String>> {
        let module = &self.modules[i].item;
        let mut links = BTreeSet::new();
        targets(module, &mut links);
        let named = |target: &Vec<String>| {
            let name = target.strip_prefix(&module.path[..])?;
            let path = match self.path_of(i, name) {
                Some(path) => path,
                // What is in a module of this one, by its full path.
                None if (module.path.len() + 1..target.len())
                    .any(|depth| self.by_path.contains_key(&target[..depth])) =>
                {
                    return None;
                }
                None => name.to_vec(),
            };
            Some((target.clone(), path))
        };
        links.into_iter().filter_map(named).collect()
    }

    /// The path of what the module `i` calls `name`; `None` if it has no
    /// such name.
    fn path_of(&self, i: usize, name: &[String]) -> Option<Vec<String>> {
        let path_of = |i: usize| self.modules[i].item.path.clone();
        let Some((first, rest)) = name.split_first() else {
            return Some(path_of(i));
        };
        let mut path = match self.find(i, first, &mut BTreeSet::new())? {
            Found::Module(module) => {
                if let Some(path) = self.path_of(module, rest) {
                    return Some(path);
                }
                path_of(module)
            }
            Found::Item(module, own) => {
                let mut path = path_of(module);
                path.push(own);
                path
            }
            Found::Elsewhere(path) => path,
        };
        path.extend_from_slice(rest);
        Some(path)
    }

    /// What the module `i`, shown at `path`, exports of others.
    fn exports(&mut self, i: usize, path: &[String]) -> Vec<Slot> {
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
                let mut item = Item::new(ItemKind::Other(KIND.into()), full.clone());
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
            let mut push = |item: Item| out.push(Slot::Item(Box::new(item)));
            match &found {
                // Not a name in a circle of them.
                Found::Elsewhere(of) if *of == full => {}
                Found::Elsewhere(of) => push(reexport(of.clone())),
                Found::Module(m) => {
                    let module = &self.modules[*m];
                    if module.documented {
                        // A module in its package is there already.
                        if module.item.path != full {
                            push(reexport(module.item.path.clone()));
                        }
                    } else {
                        let other = reexport(Vec::new());
                        out.push(Slot::Module(*m, full, Box::new(other)));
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
                        push(reexport(item.path.clone()));
                        continue;
                    }
                    if let Some(at) = self.moved.get(&found) {
                        push(reexport(at.clone()));
                        continue;
                    }
                    let visibility = |item: &Item| match item.visibility {
                        Visibility::Public => Visibility::Public,
                        _ => self.language.visibility(item, &name),
                    };
                    if items
                        .iter()
                        .any(|item| visibility(item) == Visibility::Public)
                    {
                        self.moved.insert(found.clone(), full.clone());
                    } else if module.documented || !self.private.insert(found.clone()) {
                        continue; // Where it is defined, or first exported.
                    }
                    for item in items {
                        let visibility = visibility(item);
                        if module.documented && visibility != Visibility::Public {
                            continue;
                        }
                        let mut item = item.clone();
                        item.visibility = visibility;
                        let depth = item.path.len();
                        if *own != name {
                            self.language.rename(&mut item, &name);
                        }
                        rebase(&mut item, depth, &full);
                        self.language.moved(&mut item);
                        push(item);
                    }
                }
            }
        }
        out
    }

    /// The items of `slots`, with the modules among them. `nesting` is the
    /// modules shown in each other around them.
    fn fill(&mut self, slots: Vec<Slot>, nesting: &mut Vec<usize>) -> Vec<Item> {
        let mut out = Vec::new();
        for slot in slots {
            let (m, full, mut reexport) = match slot {
                Slot::Item(item) => {
                    out.push(*item);
                    continue;
                }
                Slot::Module(m, full, reexport) => (m, full, reexport),
            };
            if let Some(at) = self.moved.get(&Found::Module(m)) {
                reexport.reexport_of = Some(at.clone());
                out.push(*reexport);
                continue;
            }
            if nesting.contains(&m) {
                continue;
            }
            self.moved.insert(Found::Module(m), full.clone());
            let mut item = self.modules[m].item.clone();
            let depth = item.path.len();
            if let Some(name) = full.last() {
                self.language.rename(&mut item, name);
            }
            rebase(&mut item, depth, &full);
            let own = std::mem::take(&mut item.members);
            item.members = self.own(m, own);
            nesting.push(m);
            let slots = self.exports(m, &full);
            item.members.extend(self.fill(slots, nesting));
            nesting.pop();
            self.language.moved(&mut item);
            out.push(item);
        }
        out
    }

    /// `members`, of the module `m` by their new paths, with a re-export
    /// for each that is elsewhere already.
    fn own(&mut self, m: usize, members: Vec<Item>) -> Vec<Item> {
        let mut out = Vec::new();
        let mut here = BTreeSet::new();
        let mut listed = BTreeSet::new();
        for member in members {
            let name = member.name().to_owned();
            if member.visibility != Visibility::Public || here.contains(&name) {
                out.push(member);
                continue;
            }
            let found = Found::Item(m, name.clone());
            let Some(at) = self.moved.get(&found) else {
                self.moved.insert(found, member.path.clone());
                here.insert(name);
                out.push(member);
                continue;
            };
            if let Some((other, module)) = at.split_last()
                && listed.insert(name.clone())
            {
                let mut item = Item::new(ItemKind::Other(KIND.into()), member.path);
                item.location = member.location;
                item.signature = Some(Signature {
                    text: Some(self.language.text(&name, &module.join("."), Some(other))),
                    ..Signature::default()
                });
                item.reexport_of = Some(at.clone());
                out.push(item);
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
                let taken = match &self.modules[from].all {
                    Some(all) => all.contains(&name),
                    None => self.language.in_all(&name),
                };
                if taken && known.insert(name.clone()) {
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
                Some(&from) => self.modules[from]
                    .whole
                    .as_ref()
                    .and_then(|name| self.find(from, name, seen))
                    .unwrap_or(Found::Module(from)),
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
        if !self.known.contains(name) || !seen.insert((i, name.to_owned())) {
            return None;
        }
        let module = &self.modules[i];
        if self.own[i].contains(name) {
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
