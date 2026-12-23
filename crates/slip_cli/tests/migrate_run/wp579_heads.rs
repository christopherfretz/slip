//! WP-579. A name which declares its entity unqualified (`class S { }`,
//! `int f() { }`, `enum E : int;`) is never offered with a qualifier: not in
//! an image the judge compiles, and not in the published one. In these
//! programs a macro body holds the first declaration beside a function which
//! stays, so the entity's definition cannot move either.
use super::wp463_ladders::{report, rows};
use super::wp571_split::{LADDERS, Run, migrate};
use super::*;

const MODES: [(&str, &[&str]); 2] = [("ordinary", &[]), ("ladders", LADDERS)];
const POLICY: &str = "stay legacy::keep\n";
/// Can move whatever happens to the rest.
const OTHER: &str = "namespace legacy { int other() { return 1; } }\n";
const MAIN: &str = "int main() { return legacy::other(); }\n";

/// The header whose macro body declares `declaration` beside `keep`.
fn forward(declaration: &str) -> String {
    beside(&format!("{declaration} void keep();"))
}

fn beside(both: &str) -> String {
    format!("namespace legacy {{\n#define BOTH {both}\nBOTH\n}}\n")
}

/// The text of the file `name` in each image the judge compiled, in order.
/// Without ladders there is only the published image.
fn images(run: &Run, name: &str) -> Vec<String> {
    let judged: Vec<_> = if get_field(&run.summary, "site_ladders") == Some(&Value::Bool(true)) {
        rows(report(&run.summary), "blame").iter().map(|p| get_str(p, "overlay")).collect()
    } else {
        vec![get_str(&run.summary, "overlay")]
    };
    let store = Store::open(&run.root.join("store"), Access::Shared).unwrap();
    judged
        .into_iter()
        .flatten()
        .map(|id| {
            let id = Digest::from_hex(id).unwrap();
            let image = store.read_object(Object::Overlay, &id).unwrap().unwrap();
            let image = Overlay::from_bytes(&image).unwrap();
            let suffix = format!("/{name}");
            let Some(file) = image.files.iter().find(|f| f.path.ends_with(suffix.as_bytes()))
            else {
                return fs::read_to_string(run.root.join("src").join(name)).unwrap();
            };
            String::from_utf8(store.read_blob(&file.post.content).unwrap().unwrap()).unwrap()
        })
        .collect()
}

/// A separate verify run accepts the published image.
fn verified(tag: &str, run: &Run) {
    let src = run.root.join("src");
    let store = run.root.join("verify-store");
    let mut args = os(&["parse", "-j", "1"]);
    for (flag, path) in [
        ("--db", src.join("compile_commands.json")),
        ("--store", store.clone()),
        ("--owned", src.clone()),
        ("--readonly", src.join("dep")),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{tag}: {out}\n{err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim();
    let overlay = get_str(&run.summary, "overlay").unwrap();
    // A name kept by the judge puts its file in the image without an edit,
    // so every file's text is published.
    {
        let from = Store::open(&run.root.join("store"), Access::Shared).unwrap();
        let to = Store::open(&store, Access::Exclusive).unwrap();
        let id = Digest::from_hex(overlay).unwrap();
        let image = from.read_object(Object::Overlay, &id).unwrap().unwrap();
        for file in &Overlay::from_bytes(&image).unwrap().files {
            to.publish_blob(&from.read_blob(&file.post.content).unwrap().unwrap()).unwrap();
        }
        to.publish_object(Object::Overlay, &image).unwrap();
    }
    let path = run.root.join("verify-report.json");
    let mut args = os(&["verify", "--round", "1", "-j", "1", "--plan", plan, "--overlay", overlay]);
    for (flag, path) in [
        ("--store", store),
        ("--declared", run.root.join("declared.decl")),
        ("--report", path.clone()),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: {out}\n{err}\n{}", run.patch);
    wp343_verified(tag, &json::parse(&fs::read(path).unwrap()).unwrap(), &run.patch);
}

/// The added lines of the patch which do not come from [`OTHER`] or [`MAIN`].
fn added(run: &Run) -> Vec<&str> {
    let lines = run.patch.lines().filter(|l| l.starts_with('+') && !l.starts_with("+++"));
    lines.map(|l| &l[1..]).filter(|l| !l.contains("other()")).collect()
}

/// The entities a stale row refuted.
fn refuted(run: &Run) -> Vec<&str> {
    let all = rows(&run.summary, "refutations").iter();
    all.filter(|r| get_str(r, "cause") == Some("split"))
        .map(|r| {
            assert!(get_str(r, "pin").is_some(), "{r:?}");
            get_str(r, "name").unwrap()
        })
        .collect()
}

/// `(name, declaration in the macro body, the definition with '@' before the
/// name, the entity's name when it is refuted)`. The text from the definition's
/// start through the name and the character after it is the head.
const HEADS: &[(&str, &str, &str, &str)] = &[
    ("class", "class S;", "class @S { };", "acme::S"),
    ("struct", "struct S;", "struct @S { int a; };", "acme::S"),
    ("union", "union U;", "union @U { int a; };", "acme::U"),
    ("attribute", "class S;", "class [[nodiscard]] @S { };", "acme::S"),
    ("redeclared", "class S;", "class @S;", "acme::S"),
    ("enum", "enum E : int;", "enum @E : int { a };", "acme::E"),
    ("enum-class", "enum class E : int;", "enum class @E : int { a };", "acme::E"),
    ("enum-opaque", "enum class E : int;", "enum class @E : int;", "acme::E"),
    ("function", "int f();", "int @f() { return 1; }", "acme::f()"),
    ("variable", "extern int v;", "int @v = 1;", "acme::v"),
    ("class-template", "template<class T> class V;", "template<class T> class @V { };", "acme::V"),
    (
        "function-template",
        "template<class T> int f(T);",
        "template<class T> int @f(T) { return 1; }",
        "acme::f",
    ),
    ("macro-body", "class S;", "HEAD_S { };", "acme::S"),
    ("macro-argument", "class S;", "HEAD(@S) { };", "acme::S"),
    ("stringized", "class S;", "NAMED(@S);", "acme::S"),
];

/// The argument is the head, and `#` makes a string of it too.
const NAMED: &str = "#define NAMED(x) class x { public: const char *name = #x; }\n";

/// The head is in every image exactly as the source has it.
fn head_is_unchanged(tag: &str, run: &Run, definition: &str) {
    let end = definition.find('@').map_or(definition.len(), |at| {
        let name = &definition[at + 1..];
        at + 2 + name.find(|c: char| !c.is_alphanumeric()).unwrap()
    });
    let head = definition[..end].replace('@', "");
    let images = images(run, "m.cpp");
    assert!(!images.is_empty(), "{tag}: {:?}", run.summary);
    for text in images {
        assert_eq!(text.matches(&head).count(), 1, "{tag}: `{head}` in\n{text}");
    }
}

/// With ladders the judge compiles an image where the definition alone moves,
/// so the head had to be written there. The entity, its two declarations and
/// `keep` stay in `legacy`, and `other` moves.
#[test]
fn wp579_a_declaring_head_stays_unqualified() {
    for &(name, declaration, definition, entity) in HEADS {
        let header = format!(
            "#define HEAD_S class S\n#define HEAD(x) class x\n{NAMED}{}",
            forward(declaration)
        );
        let written = definition.replace('@', "");
        let main = format!("#include \"fwd.h\"\nnamespace legacy {{ {written} }}\n{OTHER}{MAIN}");
        for (mode, options) in MODES {
            // Planning holds each of these entities the same way.
            let planned = ["class", "enum-class", "enum-opaque", "function"].contains(&name);
            if options.is_empty() && !planned {
                continue;
            }
            let tag = format!("wp579-{name}-{mode}");
            let run = migrate(&tag, &main, &[("fwd.h", &header)], POLICY, options, None);
            assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
            head_is_unchanged(&tag, &run, definition);
            assert!(added(&run).is_empty(), "{tag}: {}", run.patch);
            assert!(run.patch.contains("+namespace acme { int other()"), "{tag}: {}", run.patch);
            assert_eq!((run.side("movers").len(), run.side("stayers").len()), (1, 2), "{tag}");
            run.sides_agree();
            verified(&tag, &run);
            if options == LADDERS {
                assert_eq!(refuted(&run), [entity], "{tag}");
                let trial = format!("namespace acme {{ {written} }}");
                assert!(images(&run, "m.cpp")[0].contains(&trial), "{tag}");
            }
        }
    }
}

/// WP-513 offers a qualified form for a stringized argument when the name it
/// finds moves and the site stays: here `keep` and the definition are in one
/// argument. A use gets it. A head never reaches that offer, because a name
/// which declares inside an argument is refused before it is spelled.
#[test]
fn wp579_a_stringized_argument_offers_a_use_and_no_head() {
    let program = |argument: &str| {
        format!(
            "#include \"fwd.h\"\n{NAMED}#define USE(x) const char *n = #x; class x *p\n\
             #define ALL(...) __VA_ARGS__\n\
             namespace legacy {{ ALL(void keep(); {argument};) }}\n{OTHER}{MAIN}"
        )
    };
    let extra = [("fwd.h", "namespace legacy { class S; }\n")];
    let tag = "wp579-stringized-head";
    let run = migrate(tag, &program("NAMED(S)"), &extra, POLICY, LADDERS, None);
    assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
    head_is_unchanged(tag, &run, "NAMED(@S)");
    assert!(added(&run).is_empty(), "{}", run.patch);
    assert_eq!(refuted(&run), ["acme::S"]);
    run.sides_agree();
    verified(tag, &run);
    let tag = "wp579-stringized-use";
    let run = migrate(tag, &program("USE(S)"), &extra, POLICY, LADDERS, None);
    assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
    assert!(
        run.patch.contains("+namespace legacy { ALL(void keep(); USE(::acme::S);) }"),
        "{}",
        run.patch
    );
}

/// A specialization written unqualified in its template's namespace. The
/// template stays, so the specialization does too.
#[test]
fn wp579_a_specialization_head_stays_unqualified() {
    for (name, declaration, definition) in [
        ("partial", "template<class T> struct V { };", "template<class T> struct @V<T *> { };"),
        ("explicit", "template<class T> struct V;", "template<> struct @V<int> { };"),
    ] {
        let header = forward(declaration);
        let written = definition.replace('@', "");
        let main = format!("#include \"fwd.h\"\nnamespace legacy {{ {written} }}\n{OTHER}{MAIN}");
        for (mode, options) in MODES {
            let tag = format!("wp579-{name}-{mode}");
            let run = migrate(&tag, &main, &[("fwd.h", &header)], POLICY, options, None);
            assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
            head_is_unchanged(&tag, &run, definition);
            // Only `other` is left in `acme`. With ladders the opening is
            // written, and closed again around the specialization.
            for line in added(&run) {
                let closed = format!("}} namespace legacy {{  {written} }} namespace acme {{");
                assert!(line.contains(&closed), "{tag}: {line}");
            }
            assert_eq!(run.side("movers").len(), 1, "{tag}: {:?}", run.summary);
            // With ladders the template and the specialization each cost a
            // pin. Without, the head waits for the opening and costs none.
            let pins = if mode == "ladders" { 2 } else { 1 };
            assert_eq!(get_u64(&run.summary, "pins_added"), Some(pins), "{tag}");
            // The declaration names each stayer or the owner which covers it
            // (spec/verify.md, `stayer`): the template's key stands for its
            // specialization, which cannot leave the template's namespace.
            let stayers = run.side("stayers");
            let kept: std::collections::BTreeSet<_> =
                run.declared.as_ref().unwrap().kept().iter().copied().collect();
            assert!(kept.is_subset(&stayers), "{tag}: {:?}", run.summary);
            assert_eq!((stayers.len(), kept.len()), (3, 2), "{tag}: {:?}", run.summary);
            verified(&tag, &run);
        }
    }
}

/// The definition and the forward declaration are in two headers, and a macro
/// stands between the class-key and the name. A class which holds the entity
/// by value still moves.
#[test]
fn wp579_a_class_template_defined_in_another_header() {
    let fwd = forward("template<class T> class Ref;");
    let class = "namespace legacy {\ntemplate<class T> class PTR Ref {\npublic:\n  \
                 const T *data = nullptr;\n};\n}\n";
    let header = format!("#define PTR [[gsl::Pointer]]\n#include \"fwd.h\"\n{class}");
    let user = "#include \"ref.h\"\nnamespace legacy { struct Meta { Ref<char> s; }; }\n";
    let extra = [
        ("fwd.h", fwd.as_str()),
        ("ref.h", header.as_str()),
        ("user.h", user),
        ("b.cpp", "#include \"ref.h\"\nconst char *g(legacy::Ref<char> s) { return s.data; }\n"),
    ];
    let main = "#include \"user.h\"\nconst char *f(legacy::Meta m) { return m.s.data; }\n\
                int main() { return f(legacy::Meta()) == nullptr ? 5 : 1; }\n";
    for (mode, options) in MODES {
        let tag = format!("wp579-two-headers-{mode}");
        let run = migrate(&tag, main, &extra, POLICY, options, None);
        assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
        for text in images(&run, "ref.h") {
            assert!(text.contains("template<class T> class PTR Ref {"), "{tag}: {text}");
        }
        let moved = "+namespace acme { struct Meta { ::legacy::Ref<char> s; }; }";
        assert!(run.patch.contains(moved), "{tag}: {}", run.patch);
        if options == LADDERS {
            assert_eq!(refuted(&run), ["acme::Ref"], "{tag}");
        }
        run.sides_agree();
        verified(&tag, &run);
    }
}

/// The control: a use of the name beside its definition still gets the
/// qualifier, an elaborated one too.
#[test]
fn wp579_a_use_keeps_its_qualified_forms() {
    for (name, declaration, definition, uses, spelled) in [
        (
            "class",
            "class S;",
            "class @S { };",
            "class S *p; S *q;",
            "class ::legacy::S *p; ::legacy::S *q;",
        ),
        (
            "function",
            "int f();",
            "int @f() { return 1; }",
            "int g() { return f(); }",
            "int g() { return ::legacy::f(); }",
        ),
    ] {
        let header = forward(declaration);
        let written = definition.replace('@', "");
        let main =
            format!("#include \"fwd.h\"\nnamespace legacy {{ {written} {uses} }}\n{OTHER}{MAIN}");
        for (mode, options) in MODES {
            let tag = format!("wp579-use-{name}-{mode}");
            let run = migrate(&tag, &main, &[("fwd.h", &header)], POLICY, options, None);
            assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
            head_is_unchanged(&tag, &run, definition);
            assert!(run.patch.contains(spelled), "{tag}: {}", run.patch);
            run.sides_agree();
            verified(&tag, &run);
        }
    }
}

/// A friend declaration names an entity of the enclosing namespace, and an
/// alias or a using-declaration names another entity: none is a declaring
/// head.
#[test]
fn wp579_friends_and_aliases_keep_their_qualified_forms() {
    for (name, declaration, source, spelled) in [
        (
            "friend-class",
            "class S;",
            "class K { friend class S; };",
            "class K { friend class ::legacy::S; };",
        ),
        (
            "friend-function",
            "int f();",
            "class K { friend int f(); };",
            "class K { friend int ::legacy::f(); };",
        ),
        ("alias", "class S;", "using T = S;", "using T = ::legacy::S;"),
    ] {
        let header = forward(declaration);
        let main = format!("#include \"fwd.h\"\nnamespace legacy {{ {source} }}\n{OTHER}{MAIN}");
        let tag = format!("wp579-{name}");
        let run = migrate(&tag, &main, &[("fwd.h", &header)], POLICY, LADDERS, None);
        assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
        assert_eq!(added(&run), [format!("namespace acme {{ {spelled} }}")], "{tag}");
        assert!(refuted(&run).is_empty(), "{tag}: {:?}", run.summary);
        run.sides_agree();
        verified(&tag, &run);
    }
}

/// Constructors, a destructor and operators declared in their class.
#[test]
fn wp579_members_declared_in_the_class() {
    let header = forward("class S;");
    let class = "class @S { public: S(); ~S(); S &operator=(const S &); operator int(); }; \
                 S::S() { } S::~S() { }";
    let written = class.replace('@', "");
    let main = format!("#include \"fwd.h\"\nnamespace legacy {{ {written} }}\n{OTHER}{MAIN}");
    for (mode, options) in MODES {
        let tag = format!("wp579-members-{mode}");
        let run = migrate(&tag, &main, &[("fwd.h", &header)], POLICY, options, None);
        assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
        head_is_unchanged(&tag, &run, class);
        assert!(added(&run).is_empty(), "{tag}: {}", run.patch);
        for text in images(&run, "m.cpp") {
            let body = "{ public: S(); ~S(); S &operator=(const S &); operator int(); };";
            assert!(text.contains(body), "{tag}: {text}");
        }
        run.sides_agree();
        verified(&tag, &run);
    }
}

const OUT_OF_LINE: &str = "class legacy::S { };\nint legacy::f() { return 1; }\n";
const SPECIALIZED: &str = "template<> struct legacy::V<int> { };\n";

/// A head which is written qualified keeps its forms: it follows an entity
/// which moves, and is left alone when the entity stays.
#[test]
fn wp579_a_qualified_head_is_unchanged_by_the_rule() {
    let names = "class S; int f(); template<class T> struct V;";
    let main = format!("#include \"fwd.h\"\n{OUT_OF_LINE}{OTHER}{MAIN}");
    // A run which moves this specialization stops with an internal error
    // ("5 reported movers, 4 covered by final writes"), with or without the
    // rule. So only the second program, where it stays, has it.
    let more = format!("#include \"fwd.h\"\n{OUT_OF_LINE}{SPECIALIZED}{OTHER}{MAIN}");
    for (mode, options) in MODES {
        let header = format!("namespace legacy {{ {names} }}\n");
        let tag = format!("wp579-qualified-moves-{mode}");
        let run = migrate(&tag, &main, &[("fwd.h", &header)], "", options, None);
        assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
        assert!(run.side("stayers").is_empty(), "{tag}: {:?}", run.summary);
        let [image] = &images(&run, "m.cpp")[..] else { panic!("{tag}: {:?}", run.summary) };
        assert!(image.contains(&OUT_OF_LINE.replace("legacy", "acme")), "{tag}: {image}");
        verified(&tag, &run);

        let header = forward(names);
        let tag = format!("wp579-qualified-stays-{mode}");
        let run = migrate(&tag, &more, &[("fwd.h", &header)], POLICY, options, None);
        assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
        for image in images(&run, "m.cpp") {
            assert!(image.contains(&format!("{OUT_OF_LINE}{SPECIALIZED}")), "{tag}: {image}");
        }
        assert!(added(&run).is_empty(), "{tag}: {}", run.patch);
        verified(&tag, &run);
    }
}

/// A member class defined through its class (`class A::B { };`) gets the
/// qualifier in the image. It is ill-formed there, and nothing is published
/// with ladders: `other` stays too.
#[test]
fn wp579_a_member_class_defined_through_its_class() {
    let header = forward("class A { class B; };");
    let main =
        format!("#include \"fwd.h\"\nnamespace legacy {{ class A::B {{ }}; }}\n{OTHER}{MAIN}");
    let run = |mode, options| {
        migrate(
            &format!("wp579-member-class-{mode}"),
            &main,
            &[("fwd.h", &header)],
            POLICY,
            options,
            None,
        )
    };
    let ordinary = run("ordinary", &[]);
    assert!(added(&ordinary).is_empty() && !ordinary.patch.is_empty(), "{}", ordinary.patch);
    verified("wp579-member-class", &ordinary);
    let ladders = run("ladders", LADDERS);
    assert_eq!(ladders.stop(), "base_verified");
    assert!(ladders.patch.is_empty(), "{}", ladders.patch);
    let judged = images(&ladders, "m.cpp");
    assert!(judged[0].contains("class ::legacy::A::B { };"), "{}", judged[0]);
}

/// Without the ill-formed head the first image compiles and its entity is
/// declared in one namespace and defined in the other, so it does not link.
/// WP-571's rule refutes that image. This one must not land without it.
#[test]
fn wp579_a_definition_moved_alone_is_refuted() {
    let user = ("b.cpp", "#include \"fwd.h\"\nint main() { return legacy::keep(); }\n");
    for (name, declaration, read, definition, entity) in [
        ("function", "int f();", "f()", "int f() { return 0; }", "acme::f()"),
        ("variable", "extern int x;", "x", "int x = 0;", "acme::x"),
    ] {
        let header = beside(&format!("{declaration} inline int keep() {{ return {read}; }}"));
        let main = format!("#include \"fwd.h\"\nnamespace legacy {{ {definition} }}\n");
        let extra = [("fwd.h", header.as_str()), user];
        let run = migrate(&format!("wp579-alone-{name}"), &main, &extra, POLICY, LADDERS, None);
        let trial = format!("namespace acme {{ {definition} }}");
        assert!(images(&run, "m.cpp")[0].contains(&trial), "{name}: {:?}", run.summary);
        run.refuted_to_nothing(entity);
    }
}

/// Every file which reads the moved definition fails to parse, so no reader
/// can report the declaration left behind and WP-571's rule has nothing to
/// act on. No error leads to the entity. The run withdraws every edit: nothing
/// is published, and `other`, which could move, stays. Without ladders planning
/// holds the entity and `other` moves.
#[test]
fn wp579_no_reader_parses_the_moved_definition() {
    let class = "namespace legacy { class S { public: int a = 3; }; }\n";
    let define = format!("#include \"fwd.h\"\n{class}");
    let keep = "#include \"s.h\"\nint legacy::keep(S *s) { return s->a; }\n";
    let programs = [
        // The definition is in a header, and all its readers use the class.
        (
            "header",
            beside("class S; int keep(S *);"),
            "#include \"s.h\"\nint main() { legacy::S s; return legacy::keep(&s); }\n".to_owned(),
            vec![("s.h", define.as_str()), ("k.cpp", keep)],
        ),
        (
            "header-function",
            beside("class S; int keep(S *);"),
            "#include \"s.h\"\nint f(legacy::S *s) { return legacy::keep(s) + s->a; }\n\
             int main() { legacy::S s; return f(&s); }\n"
                .to_owned(),
            vec![("s.h", define.as_str()), ("k.cpp", keep)],
        ),
        (
            "one-file",
            forward("class S;"),
            "#include \"fwd.h\"\n\
             namespace legacy { class S { public: int a = 6; }; class S *p; S *q; }\n\
             int main() { legacy::S s; legacy::p = &s; legacy::q = legacy::p; return legacy::q->a; }\n"
                .to_owned(),
            vec![],
        ),
        (
            "enum",
            beside("enum class E : int; int keep(E);"),
            "#include \"fwd.h\"\nnamespace legacy { enum class E : int { a = 8 }; }\n\
             int legacy::keep(E e) { return (int)e; }\n\
             int main() { return legacy::keep(legacy::E::a); }\n"
                .to_owned(),
            vec![],
        ),
        (
            "specialization",
            beside(
                "template<class T> int f(T) { return 2; } template<> int f<int>(int); \
                 inline int keep() { return f(1); }",
            ),
            "#include \"fwd.h\"\nnamespace legacy { template<> int f<int>(int) { return 4; } }\n"
                .to_owned(),
            vec![("b.cpp", "#include \"fwd.h\"\nint main() { return legacy::keep(); }\n")],
        ),
    ];
    for (name, header, main, mut extra) in programs {
        extra.push(("fwd.h", &header));
        let main = format!("{main}{OTHER}int use() {{ return legacy::other(); }}\n");
        let run = |mode, options| {
            migrate(&format!("wp579-unread-{name}-{mode}"), &main, &extra, POLICY, options, None)
        };
        let ordinary = run("ordinary", &[]);
        assert!(ordinary.patch.contains("+namespace acme { int other()"), "{}", ordinary.patch);
        verified(name, &ordinary);
        let ladders = run("ladders", LADDERS);
        assert_eq!(ladders.stop(), "base_verified", "{name}: {:?}", ladders.summary);
        assert!(ladders.patch.is_empty(), "{name}: {}", ladders.patch);
        // In one file the image has `class ::legacy::S *p; S *q;`: a name which
        // finds the moved definition keeps its spelling, an elaborated one
        // does not. One of the errors stands at the edited `p` and pins it.
        let pins = u64::from(name == "one-file");
        assert_eq!(get_u64(&ladders.summary, "pins_added"), Some(pins), "{name}");
        assert!(refuted(&ladders).is_empty(), "{name}: {:?}", ladders.summary);
    }
}

/// The limit. The name of a deduction guide has no record of the guide it
/// declares, so the judge still compiles an image with a qualified one. It
/// is rejected, and nothing is published with ladders.
#[test]
fn wp579_a_deduction_guide_is_not_covered() {
    let header = forward("template<class T> struct G { G(T); };");
    let main =
        format!("#include \"fwd.h\"\nnamespace legacy {{ G(int) -> G<long>; }}\n{OTHER}{MAIN}");
    let run = migrate("wp579-guide", &main, &[("fwd.h", &header)], POLICY, LADDERS, None);
    assert_eq!(run.stop(), "base_verified", "{:?}", run.summary);
    assert!(run.patch.is_empty(), "{}", run.patch);
    assert_eq!(get_u64(&run.summary, "pins_added"), Some(0));
    let judged = images(&run, "m.cpp");
    assert!(judged[0].contains("::legacy::G(int) -> ::legacy::G<long>;"), "{}", judged[0]);
}
