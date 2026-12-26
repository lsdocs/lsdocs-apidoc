//! Roles that lead to items of another domain of the family, whose object
//! types have other names.

use super::*;

#[derive(Clone, Copy)]
enum Lang {
    Oc,
    Cpp,
}

impl Language for Lang {
    fn domain(&self) -> &str {
        match self {
            Lang::Oc => "oc",
            Lang::Cpp => "cpp",
        }
    }
    fn name(&self) -> &str {
        self.domain()
    }
    fn code_language(&self) -> &str {
        "text"
    }
    fn vocabulary(&self) -> Vocabulary {
        let function = Construct::new("function", ItemKind::Function, "function");
        let class = Construct::new("class", ItemKind::Class, "class");
        match self {
            Lang::Oc => Vocabulary {
                constructs: vec![
                    function,
                    class,
                    Construct::new("struct", ItemKind::Struct, "struct"),
                    Construct::new("category", ItemKind::Class, "category"),
                    Construct::new("class-method", ItemKind::Function, "class-method"),
                    Construct::new("method", ItemKind::Method, "method"),
                ],
                roles: vec![
                    RoleDecl::new("struct", &["struct"]),
                    RoleDecl::new("class", &["class"]),
                    RoleDecl::new("class-meth", &["class-method"]),
                    RoleDecl::new("meth", &["method"]),
                ],
                fallback: vec!["cpp".into()],
                ..Vocabulary::default()
            },
            Lang::Cpp => Vocabulary {
                constructs: vec![
                    function,
                    class,
                    Construct::new("struct", ItemKind::Struct, "class"),
                ],
                roles: vec![
                    RoleDecl::new("class", &["class"]),
                    RoleDecl::new("func", &["function"]),
                    RoleDecl::new("obj", &[]),
                ],
                fallback: vec!["oc".into()],
                ..Vocabulary::default()
            },
        }
    }
    fn extract(&self, options: &Value, root: &Path, run: &Run) -> Result<Extracted, String> {
        Fake.extract(options, root, run)
    }
}

struct Two;

impl Family for Two {
    type Language = Lang;
    fn name(&self) -> &str {
        "two"
    }
    fn languages(&self) -> &[Lang] {
        &[Lang::Oc, Lang::Cpp]
    }
    fn extract(&self, options: &Value, root: &Path, run: &Run) -> Result<Extracted, String> {
        Fake.extract(options, root, run)
    }
}

#[tokio::test]
async fn a_role_takes_what_is_of_its_kind_there() {
    let items = json!([
        {"kind": "struct", "path": ["Glob"], "domain": "cpp"},
        {"kind": "class", "path": ["Shape"], "domain": "cpp"},
        {"kind": "function", "path": ["f"], "domain": "cpp"},
        {"kind": "class", "path": ["More"], "construct": "category", "domain": "oc"},
        {"kind": "struct", "path": ["Point"], "domain": "oc"},
    ]);
    let md = "```{cpp:auto-struct} Glob\n```\n\n```{cpp:auto-class} Shape\n```\n\n\
        ```{cpp:auto-function} f\n```\n\n```{oc:auto-category} More\n```\n\n\
        ```{oc:auto-struct} Point\n```\n\n\
        {oc:struct}`Glob` {oc:struct}`Shape` {oc:class}`Shape` {oc:class-meth}`f` \
        {cpp:class}`More` {cpp:class}`Point`\n";
    let syntax = family_syntax(&Two, None);
    let plugin = family(Two, "0.0.0");
    let out = build_plugin(plugin, &syntax, &[("a.md", md)], json!({"items": items})).await;
    let nodes = &out.documents[0].0.children;
    assert_eq!(
        links(nodes),
        [
            "Glob -> #cpp.Glob",
            "Shape -> #cpp.Shape",
            "Point -> #oc.Point"
        ]
    );
}

/// A method of one language is none of another.
#[tokio::test]
async fn a_role_takes_no_member_for_its_kind_there() {
    let items = json!([{"kind": "class", "path": ["Ball"], "domain": "cpp", "members": [
        {"kind": "method", "path": ["Ball", "roll"], "construct": "function"}
    ]}]);
    let md = "```{cpp:auto-class} Ball\n```\n\n{oc:meth}`Ball.roll`\n";
    let syntax = family_syntax(&Two, None);
    let plugin = family(Two, "0.0.0");
    let out = build_plugin(plugin, &syntax, &[("a.md", md)], json!({"items": items})).await;
    assert_eq!(links(&out.documents[0].0.children), [""; 0]);
}

/// In a class, its name is the class, as in C++, and not its constructor.
#[tokio::test]
async fn the_name_of_a_class_in_it_is_the_class() {
    let docs = "{cpp:obj}`Ball` {cpp:func}`Ball` {cpp:obj}`Ball.Ball` {cpp:obj}`Shape`\n";
    let items = json!([
        {"kind": "class", "path": ["Ball"], "domain": "cpp", "members": [
            {"kind": "constructor", "path": ["Ball", "Ball"], "construct": "function",
             "docs": docs}
        ]},
        {"kind": "class", "path": ["m", "Shape"], "domain": "cpp", "members": [
            {"kind": "constructor", "path": ["m", "Shape", "Shape"], "construct": "function"}
        ]}
    ]);
    let md = "```{cpp:auto-class} Ball\n```\n\n```{cpp:auto-class} m.Shape\n```\n";
    let syntax = family_syntax(&Two, None);
    let plugin = family(Two, "0.0.0");
    let out = build_plugin(plugin, &syntax, &[("a.md", md)], json!({"items": items})).await;
    let found = links(&out.documents[0].0.children);
    let urls: Vec<&str> = found
        .iter()
        .filter_map(|l| l.split(" -> ").nth(1))
        .collect();
    assert_eq!(
        urls,
        [
            "#cpp.Ball",
            "#cpp.Ball.Ball",
            "#cpp.Ball.Ball",
            "#cpp.m.Shape"
        ]
    );
}
