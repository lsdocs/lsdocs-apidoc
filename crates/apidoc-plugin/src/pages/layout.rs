//! Which pages are generated, and where.

use std::collections::{BTreeMap, BTreeSet};

use lsdocs_apidoc::Item;
use lsdocs_plugin_sdk::protocol::Diagnostic;

use crate::anchors::AnchorKey;
use crate::pages::settings::{PageSettings, Split};
use crate::prepare::Prepared;
use crate::{Family, Language, Vocabulary, warning};

/// The longest part of a path, in characters, and in bytes: file systems
/// take 255, with the construct, a number and the extension.
const LONGEST: usize = 80;
const LONGEST_BYTES: usize = 200;

/// What a page is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PageKind {
    /// The pages below it: the root's, and each domain's in a family of
    /// several.
    Index,
    Module,
    Header,
    Item,
}

/// A page to generate.
#[derive(Debug)]
pub(crate) struct Page<'i> {
    /// Its source path without the extension.
    pub stem: String,
    pub kind: PageKind,
    /// The domain; `None` for the root's in a family of several.
    pub domain: Option<String>,
    /// The item it is about.
    pub item: Option<&'i Item>,
    pub title: String,
    /// The positions of the pages right below it.
    pub below: Vec<usize>,
}

/// The pages of the items `prepared`, each before those below it, and the
/// problems with the settings.
pub(crate) fn lay_out<'i, F: Family>(
    family: &F,
    settings: &PageSettings,
    prepared: &'i Prepared,
) -> (Vec<Page<'i>>, Vec<Diagnostic>) {
    let root = settings.root.clone().unwrap_or_default();
    let languages = family.languages();
    let mut matched = vec![false; settings.exclude.len()];
    let mut pages = vec![Page {
        stem: join(&root, "index"),
        kind: PageKind::Index,
        domain: match languages {
            [one] => Some(one.domain().to_owned()),
            _ => None,
        },
        item: None,
        title: settings.title.clone().unwrap_or_else(|| "API".to_owned()),
        below: Vec::new(),
    }];
    for language in languages {
        let domain = language.domain();
        let tops: Vec<&Item> = prepared
            .items
            .tops()
            .iter()
            .filter(|top| top.domain.as_deref() == Some(domain))
            .collect();
        for item in tops.iter().flat_map(|top| top.walk()) {
            let names = prepared.names.of(domain, &item.path);
            for (pattern, matched) in settings.exclude.iter().zip(&mut matched) {
                *matched |= std::iter::once(&item.path)
                    .chain(&names)
                    .any(|path| pattern.matches(domain, path));
            }
        }
        if tops.is_empty() {
            continue;
        }
        let (at, dir) = if languages.len() == 1 {
            (0, root.clone())
        } else {
            let dir = join(&root, domain);
            let page = Page {
                stem: join(&dir, "index"),
                kind: PageKind::Index,
                domain: Some(domain.to_owned()),
                item: None,
                title: language.name().to_owned(),
                below: Vec::new(),
            };
            (add(&mut pages, 0, page), dir)
        };
        let mut layout = Layout {
            domain,
            separator: language.separator(),
            vocabulary: language.vocabulary(),
            settings,
            prepared,
            names: FileNames::default(),
            seen: BTreeSet::new(),
            pages: &mut pages,
        };
        layout.members(at, &dir, &dir, &[], tops);
    }
    let unmatched = settings.exclude.iter().zip(matched).filter(|(_, m)| !m);
    let diagnostics = unmatched
        .map(|(pattern, _)| {
            let text = &pattern.text;
            warning(None, format!("pages: `exclude`: no item matches `{text}`"))
        })
        .collect();
    (pages, diagnostics)
}

/// Adds `page` below the one at `parent`.
fn add<'i>(pages: &mut Vec<Page<'i>>, parent: usize, page: Page<'i>) -> usize {
    let at = pages.len();
    pages.push(page);
    pages[parent].below.push(at);
    at
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    }
}

/// The layout of one domain's pages.
struct Layout<'l, 'i> {
    domain: &'l str,
    separator: &'l str,
    vocabulary: Vocabulary,
    settings: &'l PageSettings,
    prepared: &'i Prepared,
    names: FileNames,
    /// The items that have a page: overloads are one.
    seen: BTreeSet<AnchorKey>,
    pages: &'l mut Vec<Page<'i>>,
}

impl<'i> Layout<'_, 'i> {
    /// Adds the pages of `items`, what the page at `parent` is about: items
    /// first, then modules. The page's directory is `dir`, and `path` the
    /// module it stands for. A module that is in none is in `top`.
    fn members(
        &mut self,
        parent: usize,
        top: &str,
        dir: &str,
        path: &[String],
        items: Vec<&'i Item>,
    ) {
        let items: Vec<&Item> = items
            .into_iter()
            .flat_map(|item| {
                // The namespaces of an excluded header are not its own.
                let hidden = self.is_header(item) && self.excluded(item);
                let inner = item.members.iter().filter(|m| self.is_module(m));
                std::iter::once(item).chain(inner.filter(move |_| hidden))
            })
            .collect();
        let items: Vec<&Item> = items
            .into_iter()
            .filter(|item| {
                let key = self.prepared.anchors.key(self.domain, item);
                self.has_page(item, parent) && self.seen.insert(key)
            })
            .collect();
        // A module has the address `x/`, and keeps it.
        let (modules, others): (Vec<_>, Vec<_>) =
            items.into_iter().partition(|item| self.is_directory(item));
        let mut dirs = Vec::new();
        for item in modules {
            let in_dir = item.path.starts_with(path) && !path.is_empty();
            let (from, rest) = if in_dir {
                (dir, &item.path[path.len()..])
            } else {
                (top, &item.path[..])
            };
            let parts: Vec<&str> = rest
                .iter()
                .flat_map(|part| part.split('/'))
                .filter(|part| !part.is_empty())
                .collect();
            let mut at = from.to_owned();
            if let Some((last, above)) = parts.split_last() {
                for part in above {
                    at = join(&at, &self.names.directory(&at, part, "module"));
                }
                let construct = self.construct(item);
                let whole = self.is_whole(item, parent);
                at = join(&at, &self.names.home(&at, last, &construct, whole));
            }
            dirs.push((item, at));
        }
        for item in others {
            let what = self.construct(item);
            let name = self.names.file(dir, item.name(), &what);
            let page = Page {
                stem: join(dir, &name),
                ..self.page(PageKind::Item, item)
            };
            add(self.pages, parent, page);
        }
        for (item, dir) in dirs {
            let header = self.is_header(item);
            // The namespaces a header opens are beside it.
            let (inner, beside): (Vec<&Item>, Vec<&Item>) = item
                .members
                .iter()
                .partition(|m| !(header && self.is_module(m)));
            if self.is_whole(item, parent) {
                let kind = if header {
                    PageKind::Header
                } else {
                    PageKind::Module
                };
                let page = Page {
                    stem: join(&dir, "index"),
                    ..self.page(kind, item)
                };
                let at = add(self.pages, parent, page);
                self.members(at, top, &dir, &item.path, inner);
            }
            if !beside.is_empty() {
                self.members(parent, top, top, &[], beside);
            }
        }
    }

    /// Whether the module or header `item` has a page, not only those for
    /// the namespaces a header opens: one with nothing else and no doc
    /// comment has none.
    fn is_whole(&self, item: &Item, parent: usize) -> bool {
        !self.is_header(item)
            || item.members.is_empty()
            || item.docs.is_some()
            || item
                .members
                .iter()
                .any(|m| !self.is_module(m) || !self.has_page(m, parent))
    }

    fn page(&self, kind: PageKind, item: &'i Item) -> Page<'i> {
        Page {
            stem: String::new(),
            kind,
            domain: Some(self.domain.to_owned()),
            item: Some(item),
            title: item.qualified(self.separator),
            below: Vec::new(),
        }
    }

    /// Whether `item`, in what the page at `parent` is about, has a page.
    fn has_page(&self, item: &Item, parent: usize) -> bool {
        let split = match self.settings.split {
            _ if self.is_directory(item) => true,
            // In no module.
            _ if self.pages[parent].item.is_none() => true,
            Split::Module => false,
            Split::Class => item.kind.is_type(),
            Split::Item => true,
        };
        split
            && item.reexport_of.is_none()
            && (self.is_directory(item) || self.vocabulary.placeable(item))
            && !self.excluded(item)
    }

    fn excluded(&self, item: &Item) -> bool {
        let names = self.prepared.names.of(self.domain, &item.path);
        self.settings.exclude.iter().any(|pattern| {
            std::iter::once(&item.path)
                .chain(&names)
                .any(|path| pattern.matches(self.domain, path))
        })
    }

    fn is_header(&self, item: &Item) -> bool {
        self.vocabulary.is_page(item)
    }

    fn is_module(&self, item: &Item) -> bool {
        item.kind.is_module() && !self.is_header(item)
    }

    fn is_directory(&self, item: &Item) -> bool {
        item.kind.is_module() || self.is_header(item)
    }

    fn construct(&self, item: &Item) -> String {
        self.vocabulary
            .construct_of(item)
            .map_or_else(|| item.kind.label().replace(' ', "-"), |c| c.name.clone())
    }
}

/// The names in each directory. Two that differ only by case, or a page and
/// a directory of one name, are the same file or address somewhere.
#[derive(Default)]
struct FileNames {
    /// The names taken in each directory, in lowercase.
    taken: BTreeMap<String, BTreeSet<String>>,
    /// The name each part of a module's path has in a directory.
    directories: BTreeMap<(String, String), String>,
    /// The directories that are a module's, which has their index page.
    homes: BTreeSet<(String, String)>,
}

impl FileNames {
    /// The directory in `dir` of the part `part` of a module's path.
    fn directory(&mut self, dir: &str, part: &str, what: &str) -> String {
        let key = (dir.to_owned(), part.to_owned());
        if let Some(name) = self.directories.get(&key) {
            return name.clone();
        }
        let name = self.file(dir, part, what);
        self.directories.insert(key, name.clone());
        name
    }

    /// The directory in `dir` of the module, a `what`, whose path ends in
    /// `part`: another, if that is the home of a module of the same parts.
    /// It is the module's home if it `has_page`.
    fn home(&mut self, dir: &str, part: &str, what: &str, has_page: bool) -> String {
        let mut name = self.directory(dir, part, what);
        if has_page && !self.homes.insert((dir.to_owned(), name.clone())) {
            name = self.file(dir, part, what);
            self.homes.insert((dir.to_owned(), name.clone()));
        }
        name
    }

    /// A name in `dir` for the `what` that is called `name`.
    fn file(&mut self, dir: &str, name: &str, what: &str) -> String {
        let safe = file_name(name);
        let taken = self.taken.entry(dir.to_owned()).or_default();
        let mut free = |name: &str| {
            let name = name.to_lowercase();
            !is_reserved(&name) && taken.insert(name)
        };
        if free(&safe) {
            return safe;
        }
        let with = format!("{safe}-{what}");
        let mut name = with.clone();
        let mut n = 2;
        while !free(&name) {
            name = format!("{with}-{n}");
            n += 1;
        }
        name
    }
}

/// `name` without what a file name or link cannot have.
fn file_name(name: &str) -> String {
    let mut out: String = name
        .chars()
        .take(LONGEST)
        .map(|c| match c {
            '/' | '<' | '>' | ':' | '"' | '\\' | '|' | '?' | '*' | '#' | '%' | '`' => '-',
            c if c.is_whitespace() || c.is_control() => '-',
            c => c,
        })
        .collect();
    while out.len() > LONGEST_BYTES {
        out.pop();
    }
    if out.chars().all(|c| c == '.') {
        return "-".to_owned();
    }
    // Windows drops it.
    if out.ends_with('.') {
        out.pop();
        out.push('-');
    }
    out
}

/// Whether `name`, in lowercase, is the page of the directory itself, or a
/// device on Windows, whatever its extension.
fn is_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default();
    let port = |prefix: &str| {
        stem.strip_prefix(prefix)
            .is_some_and(|n| n.len() == 1 && n.bytes().all(|b| b.is_ascii_digit()))
    };
    name == "index" || matches!(stem, "con" | "prn" | "aux" | "nul") || port("com") || port("lpt")
}
