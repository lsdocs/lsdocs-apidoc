//! What modules export of each other, as extractors resolve it.

#![allow(clippy::unwrap_used, clippy::panic)]

use lsdocs_apidoc::{Item, ItemKind, Signature, SignatureLink, Visibility};

use crate::reexports::{Import, Module, Reexports, resolve};

struct Lang;

impl Reexports for Lang {
    fn text(&self, name: &str, module: &str, item: Option<&str>) -> String {
        format!("{name} = {module}:{}", item.unwrap_or("*"))
    }
    fn visibility(&self, item: &Item, name: &str) -> Visibility {
        if name.starts_with('_') || item.docs.as_deref() == Some("secret") {
            Visibility::Private
        } else {
            Visibility::Public
        }
    }
    fn in_all(&self, name: &str) -> bool {
        name != "default"
    }
}

fn path(name: &str) -> Vec<String> {
    name.split('.').map(str::to_owned).collect()
}

/// The module `name`, documented unless it starts with `_`, which defines
/// `items` and has `imports`: `Name=from:item`, `*=from`, and with a `-`
/// before it, one that is not exported.
fn module(name: &str, items: &[&str], imports: &[&str]) -> Module {
    let mut item = Item::new(ItemKind::Module, path(name));
    for own in items {
        let mut class = Item::new(ItemKind::Class, path(&format!("{name}.{own}")));
        let member = Item::new(ItemKind::Method, path(&format!("{name}.{own}.m")));
        class.members.push(member);
        if own.starts_with('_') {
            class.visibility = Visibility::Private;
        }
        item.members.push(class);
    }
    let imports = imports
        .iter()
        .map(|written| {
            let (written, exported) = match written.strip_prefix('-') {
                Some(rest) => (rest, false),
                None => (*written, true),
            };
            let (name, from) = written.split_once('=').unwrap();
            let (from, item) = match from.split_once(':') {
                Some((from, item)) => (from, Some(item.to_owned())),
                None => (from, None),
            };
            Import {
                name: Some(name.to_owned()).filter(|n| n != "*"),
                from: path(from),
                written: from.to_owned(),
                item,
                exported,
                location: None,
            }
        })
        .collect();
    Module {
        item,
        all: None,
        whole: None,
        documented: !name.split('.').any(|part| part.starts_with('_')),
        imports,
    }
}

/// The members of the module `name`: what each is, or is a re-export of.
fn members(modules: &[Module], name: &str) -> Vec<String> {
    let module = modules.iter().find(|m| m.item.path == path(name)).unwrap();
    module
        .item
        .members
        .iter()
        .flat_map(Item::walk)
        .map(|i| match &i.reexport_of {
            Some(of) => format!("{} -> {}", i.qualified("."), of.join(".")),
            None => i.qualified("."),
        })
        .collect()
}

fn resolved(mut modules: Vec<Module>) -> Vec<Module> {
    resolve(&mut modules, &Lang, &mut |_| None);
    modules
}

#[test]
fn public_items_stay_where_they_are_defined() {
    let modules = resolved(vec![
        module(
            "p",
            &[],
            &["A=p.a:A", "B=p.a:A", "Path=pathlib:Path", "-X=p.a:X"],
        ),
        module("p.a", &["A", "X"], &[]),
    ]);
    assert_eq!(
        members(&modules, "p"),
        ["p.A -> p.a.A", "p.B -> p.a.A", "p.Path -> pathlib.Path"]
    );
    assert_eq!(
        members(&modules, "p.a"),
        ["p.a.A", "p.a.A.m", "p.a.X", "p.a.X.m"]
    );
    let text = |i: usize| {
        let signature = modules[0].item.members[i].signature.as_ref().unwrap();
        signature.text.clone().unwrap()
    };
    assert_eq!(text(1), "B = p.a:A");
}

#[test]
fn hidden_items_are_where_they_are_exported() {
    let modules = resolved(vec![
        module("p.q.r", &[], &["C=p._x:C"]),
        module("p", &[], &["C=p.q:C", "D=p.q:_D"]),
        module("p.q", &["_D"], &["C=p._x:C", "E=p._x:C"]),
        module("p._x", &["C"], &[]),
    ]);
    // In the module with the shortest path, whichever comes first.
    assert_eq!(members(&modules, "p"), ["p.C", "p.C.m", "p.D", "p.D.m"]);
    assert_eq!(
        members(&modules, "p.q"),
        ["p.q._D", "p.q._D.m", "p.q.C -> p.C", "p.q.E -> p.C"]
    );
    assert_eq!(members(&modules, "p.q.r"), ["p.q.r.C -> p.C"]);
}

/// An item its module hides on purpose stays hidden.
#[test]
fn private_items_stay_private() {
    let mut modules = vec![
        module("p", &[], &["A=p.a:A", "B=p._x:B"]),
        module("p.a", &["A"], &[]),
        module("p._x", &["B"], &[]),
    ];
    for i in [1, 2] {
        let item = &mut modules[i].item.members[0];
        item.docs = Some("secret".into());
        item.visibility = Visibility::Private;
    }
    let modules = resolved(modules);
    assert_eq!(members(&modules, "p"), ["p.B", "p.B.m"]);
    assert_eq!(modules[0].item.members[0].visibility, Visibility::Private);
}

#[test]
fn everything_of_a_module() {
    let modules = resolved(vec![
        module("p", &["A"], &["*=p._x", "*=p.y", "*=os", "D=p.y:D"]),
        module(
            "p._x",
            &["A", "B", "_C", "default"],
            &["*=p._z", "-Used=p.y:D"],
        ),
        module("p._z", &["Z"], &["*=p._x"]),
        module("p.y", &["B", "D", "Y"], &[]),
    ]);
    // Its own first, then those by name, then the first of each.
    assert_eq!(
        members(&modules, "p"),
        [
            "p.A",
            "p.A.m",
            "p.D -> p.y.D",
            "p.B",
            "p.B.m",
            "p.Z",
            "p.Z.m",
            "p.Y -> p.y.Y"
        ]
    );
}

/// Through imports that are only used, and a submodule by its name.
#[test]
fn whole_modules() {
    let modules = resolved(vec![
        module(
            "p",
            &[],
            &["a=p:a", "ns=p.a", "x=p._x", "again=p._x", "A=p._x:A"],
        ),
        module("p.a", &["A"], &[]),
        module("p._x", &["B"], &["A=p.a:A", "me=p._x"]),
    ]);
    assert_eq!(
        members(&modules, "p"),
        [
            "p.ns -> p.a",
            "p.x",
            "p.x.B",
            "p.x.B.m",
            "p.x.A -> p.a.A",
            "p.x.me -> p.x",
            "p.again -> p.x",
            "p.A -> p.a.A"
        ]
    );
}

#[test]
fn circles_end() {
    let modules = resolved(vec![
        module("a", &[], &["X=b:X", "*=b", "me=a"]),
        module("b", &[], &["X=a:X", "*=a"]),
    ]);
    assert_eq!(members(&modules, "a"), ["a.me -> a"]);
}

/// Of several imports by one name, one of a module that was read.
#[test]
fn an_import_for_when_another_fails() {
    for imports in [
        ["f=p._fast:f", "f=p._slow:f"],
        ["f=p._slow:f", "f=p._fast:f"],
    ] {
        let modules = resolved(vec![
            module("p", &[], &imports),
            module("p._slow", &["f"], &[]),
        ]);
        assert_eq!(members(&modules, "p"), ["p.f", "p.f.m"]);
    }
}

/// Only the modules something is exported of are read, once.
#[test]
fn modules_are_read_for_what_is_exported() {
    let mut others = vec![
        module("p._x", &["A"], &["B=p._y:B", "-C=p._z:C", "*=p._w"]),
        module("p._y", &["B"], &[]),
        module("p._z", &["C"], &[]),
        module("p._w", &[], &["-D=p._v:D"]),
        module("p._v", &["D"], &[]),
    ];
    let mut asked = Vec::new();
    let mut modules = vec![module("p", &[], &["C=p._x:C", "D=p._x:D", "-U=p._u:U"])];
    resolve(&mut modules, &Lang, &mut |wanted| {
        asked.push(wanted.join("."));
        let i = others.iter().position(|m| m.item.path == wanted)?;
        Some(others.remove(i))
    });
    assert_eq!(members(&modules, "p"), ["p.C", "p.C.m", "p.D", "p.D.m"]);
    assert_eq!(others.len(), 1, "{others:?}");
    assert_eq!(others[0].item.path, path("p._y"));
    assert!(!asked.contains(&"p._u".to_owned()), "{asked:?}");
    let once: std::collections::BTreeSet<_> = asked.iter().collect();
    assert_eq!(once.len(), asked.len());
}

/// What a module exported whole defines is in one place too: rather where
/// it is exported by its own name.
#[test]
fn modules_exported_whole_and_by_item() {
    let modules = resolved(vec![
        module("p", &[], &["ns=p._x", "f=p._x:f"]),
        module("p.q", &[], &["f=p._x:f", "g=p._x:g", "h=p._x:h"]),
        module("p._x", &["f", "g", "_i"], &["h=p._y:h", "k=p._y:k"]),
        module("p._y", &["h", "k"], &[]),
    ]);
    assert_eq!(
        members(&modules, "p"),
        [
            "p.ns",
            "p.ns.f -> p.f",
            "p.ns.g -> p.q.g",
            "p.ns._i",
            "p.ns._i.m",
            "p.ns.h -> p.q.h",
            "p.ns.k",
            "p.ns.k.m",
            "p.f",
            "p.f.m"
        ]
    );
    assert_eq!(
        members(&modules, "p.q"),
        ["p.q.f -> p.f", "p.q.g", "p.q.g.m", "p.q.h", "p.q.h.m"]
    );
    let f = modules[0].item.members[0].members[0].signature.clone();
    assert_eq!(f.unwrap().text.unwrap(), "f = p:f");
}

/// One that stays private is not listed by those that export it later.
#[test]
fn private_items_are_not_listed() {
    let mut hidden = module("p._x", &["s"], &[]);
    hidden.item.members[0].docs = Some("secret".into());
    hidden.item.members[0].visibility = Visibility::Private;
    let modules = resolved(vec![
        module("p", &[], &["s=p._x:s", "t=p._x:s"]),
        module("p.q", &[], &["s=p._x:s"]),
        hidden,
    ]);
    assert_eq!(members(&modules, "p"), ["p.s", "p.s.m"]);
    assert_eq!(modules[0].item.members[0].visibility, Visibility::Private);
    assert_eq!(members(&modules, "p.q"), Vec::<String>::new());
}

/// The links in signatures lead to where the items are.
#[test]
fn links_follow_moved_items() {
    let targets = [
        "p._x.C",
        "p._x.C.m",
        "p._y.sub.D",
        "p.a.A",
        "p._x._H",
        "q.Z",
    ];
    let mut hidden = module("p._x", &["C", "_H"], &[]);
    let signature = Signature {
        links: targets
            .iter()
            .map(|target| SignatureLink {
                target: path(target),
                ..SignatureLink::default()
            })
            .collect(),
        ..Signature::default()
    };
    let method = &mut hidden.item.members[0].members[0];
    method.signature = Some(signature.clone());
    let mut overload = method.clone();
    overload.overloads = Vec::new();
    method.overloads = vec![overload];
    let mut own = module("p.a", &["A"], &[]);
    own.item.members[0].signature = Some(signature);
    let modules = resolved(vec![
        module("p", &[], &["C=p._x:C", "y=p._y"]),
        own,
        hidden,
        module("p._y", &[], &["sub=p._y.sub"]),
        module("p._y.sub", &["D"], &[]),
    ]);
    let links = |item: &Item| -> Vec<String> {
        let links = item.signature.as_ref().unwrap().links.iter();
        links.map(|l| l.target.join(".")).collect()
    };
    let moved = ["p.C", "p.C.m", "p.y.sub.D", "p.a.A", "p._x._H", "q.Z"];
    let method = &modules[0].item.members[0].members[0];
    assert_eq!(links(method), moved);
    assert_eq!(links(&method.overloads[0]), moved);
    assert_eq!(links(&modules[1].item.members[0]), moved);
}

/// A link may name something as its module does: by what it imports, too.
#[test]
fn links_follow_imports() {
    let names = [
        "p.a.Own",
        "p.a.B",
        "p.a.B.m",
        "p.a.Renamed",
        "p.a.Hidden",
        "p.a.star",
        "p.a.mod.Y",
        "p.a.mod.None",
        "p.a.np.ndarray",
        "p.a.Path",
        "p.a.int",
        "p.a.os.path.X",
        "p.a.Loop",
        "p.a",
        "p.b.X",
    ];
    let mut using = module(
        "p.a",
        &["Own"],
        &[
            "-B=p.b:X",
            "-Renamed=p._barrel:Z",
            "-Hidden=p._barrel:H",
            "-*=p.c",
            "-mod=p.b",
            "-np=numpy",
            "-Path=pathlib:Path",
            "-Loop=p.a:Loop",
        ],
    );
    using.item.members[0].signature = Some(Signature {
        links: names
            .iter()
            .map(|name| SignatureLink {
                target: path(name),
                ..SignatureLink::default()
            })
            .collect(),
        ..Signature::default()
    });
    let modules = resolved(vec![
        module("p", &[], &["Shown=p._barrel:H", "Zed=p._x:Z"]),
        using,
        module("p.b", &["X"], &["-Y=p.c:star"]),
        module("p.c", &["star"], &[]),
        module("p._barrel", &[], &["Z=p._x:Z", "*=p._x"]),
        module("p._x", &["Z", "H"], &[]),
    ]);
    let own = &modules[1].item.members[0];
    let links = own.signature.as_ref().unwrap().links.iter();
    let links: Vec<String> = links.map(|l| l.target.join(".")).collect();
    assert_eq!(
        links,
        [
            "p.a.Own",
            "p.b.X",
            "p.b.X.m",
            "p.Zed",
            "p.Shown",
            "p.c.star",
            "p.c.star",
            "p.b.None",
            "numpy.ndarray",
            "pathlib.Path",
            // Not of the module: a builtin, or a module by its full name.
            "int",
            "os.path.X",
            "p.a.Loop",
            "p.a",
            "p.b.X",
        ]
    );
}

/// A package names its modules in full, though it imports none.
#[test]
fn links_to_modules_of_a_package_stay() {
    let mut package = module("p", &["A"], &[]);
    package.item.members[0].signature = Some(Signature {
        links: ["p.a.X", "p.a"]
            .map(|target| SignatureLink {
                target: path(target),
                ..SignatureLink::default()
            })
            .to_vec(),
        ..Signature::default()
    });
    let modules = resolved(vec![package, module("p.a", &["X"], &[])]);
    let signature = modules[0].item.members[0].signature.as_ref().unwrap();
    assert_eq!(signature.links[0].target.join("."), "p.a.X");
    // Not imported, `a` is a global that has the name of a module.
    assert_eq!(signature.links[1].target.join("."), "a");
}

/// Modules that are not documented are read for what links name, too, and
/// overloads have links.
#[test]
fn links_follow_modules_only_they_need() {
    let mut using = module("a", &["Own"], &["-X=_compat:X", "-Unused=_unused:U"]);
    let link = |name: &str| {
        Some(Signature {
            links: vec![SignatureLink {
                target: path(name),
                ..SignatureLink::default()
            }],
            ..Signature::default()
        })
    };
    let own = &mut using.item.members[0];
    own.signature = link("a.X");
    let mut overload = own.clone();
    overload.signature = link("a.X.m");
    own.overloads = vec![overload];
    let mut modules = vec![module("p", &[], &["X=_impl:X"]), using];
    let mut read = Vec::new();
    resolve(&mut modules, &Lang, &mut |path| {
        read.push(path.join("."));
        match path.join(".").as_str() {
            "_compat" => Some(module("_compat", &[], &["X=_impl:X"])),
            "_impl" => Some(module("_impl", &["X"], &[])),
            _ => None,
        }
    });
    let own = &modules[1].item.members[0];
    let target = |item: &Item| item.signature.as_ref().unwrap().links[0].target.join(".");
    assert_eq!(target(own), "p.X");
    assert_eq!(target(&own.overloads[0]), "p.X.m");
    assert!(!read.contains(&"_unused".to_owned()), "{read:?}");
}

/// Names no module has are not looked for in all of them.
#[test]
fn links_in_modules_that_import_each_other_whole() {
    let name = |i: usize| format!("m{i}");
    let modules = (0..400).map(|i| {
        let others = [1, 7, 31].map(|step| format!("-*=m{}", (i + step) % 400));
        let others: Vec<&str> = others.iter().map(String::as_str).collect();
        let own = format!("C{i}");
        let mut one = module(&name(i), &[&own], &others);
        one.item.members[0].signature = Some(Signature {
            links: (0..40)
                .map(|n| SignatureLink {
                    target: vec![name(i), format!("global{n}")],
                    ..SignatureLink::default()
                })
                .collect(),
            ..Signature::default()
        });
        one
    });
    let modules = resolved(modules.collect());
    let signature = modules[3].item.members[0].signature.as_ref().unwrap();
    assert_eq!(signature.links[0].target, ["global0"]);
}
