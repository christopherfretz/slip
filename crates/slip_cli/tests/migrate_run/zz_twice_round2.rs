//! Review probe: textual-copy controls for the names the table spells
//! through a macro, the ends and rows of the same-scope shapes, and more
//! operand-only written references.
use super::*;

fn accepted(tag: &str, header: &str, main: &str, name: &str) -> bool {
    let r = check_frontend_two_differing_readings_at_offset(tag, "c++17", header, main, name);
    println!(
        "COPY {tag} accepted {} by-entity {:?} {:?}",
        r.is_ok(),
        differ_by_entity(header, main, name),
        r
    );
    r.is_ok()
}

/// The stricter check: the rows at the name, in order, as (entity, the
/// entities the definition's lookup found), once per inclusion.
fn differ_by_entity(header: &str, main: &str, name: &str) -> Result<bool, u32> {
    let target = header.find(name).unwrap() as u32;
    let files = [("twice.inc", header), ("m.cpp", main)];
    let snippet = Snippet { files: &files, main: "m.cpp", include: &[""], std: "c++17" };
    let extra = Extra { args: &[], target: None, ..Default::default() };
    parse_with_tables(&snippet, &extra, |p| {
        let mut at: std::collections::BTreeMap<u32, Vec<_>> = std::collections::BTreeMap::new();
        for (id, row) in p.ast.written_refs.iter() {
            let loc = p.sm.expansion_loc(row.range.lo);
            let Some((fid, off)) = p.sm.offset_of(loc) else { continue };
            if off != target || !p.path(fid).is_some_and(|x| x.ends_with("twice.inc")) {
                continue;
            }
            let (_, inc) = p.sm.offset_of(p.sm.include_loc(loc)).unwrap();
            let defs = p
                .ast
                .written_refs
                .found_at_definition(id)
                .map(|fs| fs.decls.iter().map(|d| d.decl).collect::<Vec<_>>());
            at.entry(inc).or_default().push((row.entity, defs));
        }
        let sides: Vec<_> = at.into_values().collect();
        if p.errors != 0 { Err(p.errors) } else { Ok(sides.len() == 2 && sides[0] != sides[1]) }
    })
    .unwrap()
}

/// The stricter check accepts every program of the tables.
#[test]
fn zz_twice_entity_check_accepts_the_tables() {
    let mut bad = Vec::new();
    let mut one = |name: String, h: &str, m: &str, at: &str| {
        let r = differ_by_entity(h, m, at);
        println!("TABLE {name} {r:?}");
        if r != Ok(true) {
            bad.push(name);
        }
    };
    for c in PUBLISHED_CASES {
        one(format!("pub {}", c.name), c.header, c.main, c.name_at_issue);
    }
    for c in ENGINE_REFUSED_CASES {
        one(format!("ref {}", c.name), c.header, c.main, c.name_at_issue);
    }
    for c in WRONG_TWIN_CASES {
        one(format!("twin {}", c.name), c.pre_header, c.pre_main, c.name_at_issue);
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// Both inclusions read the migrated name the same way, so the check must
/// refuse each program.
#[test]
fn zz_twice_macro_spelled_copies_are_refused() {
    let mut bad = Vec::new();
    let case = |name: &str| PUBLISHED_CASES.iter().find(|c| c.name == name).unwrap();
    let c = case("template-arg-list");
    let main = c.main.replace("legacy::W2", "legacy::W1");
    if accepted("template-arg-list", c.header, &main, c.name_at_issue) {
        bad.push("template-arg-list");
    }
    let twin = |name: &str| WRONG_TWIN_CASES.iter().find(|c| c.name == name).unwrap();
    let c = twin("template-arg-list");
    let main = c.pre_main.replace(
        "template <class X> struct Wrap { static constexpr int v = 4; };",
        "using legacy::Wrap;",
    );
    assert_ne!(main, c.pre_main);
    if accepted("twin-template-arg-list", c.pre_header, &main, c.name_at_issue) {
        bad.push("twin-template-arg-list");
    }
    let c = twin("qualified-rebound");
    let main = c.pre_main.replace("namespace legacy = other;\n", "");
    assert_ne!(main, c.pre_main);
    if accepted("twin-qualified-rebound", c.pre_header, &main, c.name_at_issue) {
        bad.push("twin-qualified-rebound");
    }
    let c = twin("dependent-call-in-template-arg-list");
    let main = c
        .pre_main
        .replace("namespace legacy = other;\n", "")
        .replace("ns2::Box<long>", "ns2::Box<legacy::A>");
    if accepted("twin-dependent-call", c.pre_header, &main, c.name_at_issue) {
        bad.push("twin-dependent-call");
    }
    let c = ENGINE_REFUSED_CASES.iter().find(|c| c.name == "using-declaration").unwrap();
    let main = c.main.replace("target = other", "target = legacy");
    assert_ne!(main, c.main);
    if accepted("using-declaration", c.header, &main, c.name_at_issue) {
        bad.push("using-declaration");
    }
    let c = case("base-class");
    let main = c.main.replace("struct Base { int v = 4; };", "using legacy::Base;");
    assert_ne!(main, c.main);
    if accepted("base-class", c.header, &main, c.name_at_issue) {
        bad.push("base-class");
    }
    let c = case("alias-template");
    let main = c.main.replace(
        "template <class T> struct Wrap { static constexpr int v = 4; };",
        "using legacy::Wrap;",
    );
    assert_ne!(main, c.main);
    if accepted("alias-template", c.header, &main, c.name_at_issue) {
        bad.push("alias-template");
    }
    let main = "namespace legacy { namespace p {} }\n#define NS p\n#include \"twice.inc\"\n#include \"twice.inc\"\n";
    if accepted("directive", "using namespace legacy::NS;\n", main, "NS;") {
        bad.push("directive");
    }
    let main = "namespace legacy { inline int g(int) { return 3; } }\n#define NS legacy\n#define NAME one\n#include \"twice.inc\"\n#undef NAME\n#define NAME two\n#include \"twice.inc\"\n";
    if accepted("operand", "extern char NAME[sizeof(NS::g(0))];\n", main, "g(0)") {
        bad.push("operand");
    }
    // The controls of the table, with the reason each is refused for.
    let main = "template <int N> struct Hold { static constexpr int v = N; };\nnamespace legacy {\ntemplate <class T> struct Wrap { static constexpr int v = 3; };\ninline int def_val() { return 3; }\nconstexpr int f(int) { return 3; }\n}\nusing namespace legacy;\nnamespace ns1 {\n#include \"twice.inc\"\n}\nnamespace ns2 {\n#include \"twice.inc\"\n}\nint main() {}\n";
    for (n, h, at) in [
        ("alias-template", "template <class T> using Pick = Wrap<T>;\n", "Wrap<T>"),
        ("default-argument", "inline int pick(int x = def_val()) { return x; }\n", "def_val()"),
        ("ordinary-vs-adl", "inline int call(int x) { return f(x); }\n", "f(x)"),
        (
            "base-class",
            "struct Derived : Wrap<int> { int get() const { return v; } };\ninline int use_derived() { return Derived{}.get(); }\n",
            "Wrap<int>",
        ),
        (
            "dependent-call",
            "template <class T> struct Box { static constexpr int val = Hold<f(T{})>::v; };\n",
            "f(T{})",
        ),
    ] {
        accepted(&format!("landed-{n}"), h, main, at);
    }
    assert!(bad.is_empty(), "the check accepts textual copies: {bad:?}");
}

/// Prints the rows and the ends of each same-scope shape.
#[test]
fn zz_twice_same_scope_ends() {
    for case in SAME_SCOPE_AND_DEP_SHAPES {
        let standard = "c++17";
        let main = format!("{SAME_SCOPE_LIB}{}", case.main.replace("LATER", SAME_SCOPE_LATER));
        let mut post_main = main.replace("legacy", "acme");
        for (from, to) in case.swap {
            post_main = post_main.replacen(from, to, 1);
        }
        let root = test_root(&format!("zz-r2-{}", case.name));
        let (pre, post) = (root.join("pre"), root.join("post"));
        for (dir, h, m) in [(&pre, case.pre_header, &main), (&post, case.post_header, &post_main)] {
            fs::create_dir_all(dir).unwrap();
            fs::write(dir.join("twice.inc"), h).unwrap();
            fs::write(dir.join("m.cpp"), m).unwrap();
        }
        let gcc = |dir: &Path| {
            let out = proc::program("g++-13")
                .args(["-std=c++17", "-w", "-I"])
                .arg(dir)
                .arg(dir.join("m.cpp"))
                .arg("-o")
                .arg(dir.join("g"))
                .output()
                .unwrap();
            if out.status.success() {
                format!("{:?}", proc::program(dir.join("g")).status().unwrap().code())
            } else {
                String::from_utf8_lossy(&out.stderr).lines().take(4).collect::<Vec<_>>().join(" | ")
            }
        };
        println!("SHAPE {} gcc pre {} post {}", case.name, gcc(&pre), gcc(&post));
        let rule = Some("relocate legacy => :: acme\n");
        let (rc, out, _) = run_hand_verify(&root, standard, "m.cpp", &pre, &post, rule);
        println!("  verify {rc} {:?}", verify_finding_rows(&out));
        for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS_LIMITED)] {
            let tag = format!("zz-r2-{}-{mode}", case.name);
            let run =
                migrate_at_forty(standard, &tag, &main, &[("twice.inc", case.pre_header)], options);
            println!("  {mode} stop {} published {}", run.stop(), !run.patch.is_empty());
        }
    }
}

/// Operand-only twins, each against the same text written out in `m.cpp`:
/// the header included twice must get the answer the written-out text gets.
#[test]
fn zz_twice_more_operand_only_twins() {
    let mut bad = Vec::new();
    for (name, header, body, std) in [
        ("one-array-redeclared", "extern int arr[sizeof(NS::g(0))];\n", false, "c++17"),
        ("one-function-redeclared", "decltype(NS::g(0)) same();\n", false, "c++17"),
        ("static-assert", "static_assert(sizeof(NS::g(0)) == 4);\n", false, "c++17"),
        ("noexcept", "void NAME() noexcept(noexcept(NS::g(0)));\n", false, "c++17"),
        (
            "default-template-argument",
            "template <int N = sizeof(NS::g(0))> struct NAME {};\n",
            false,
            "c++17",
        ),
        ("enumerator", "enum class NAME { e = sizeof(NS::g(0)) };\n", false, "c++17"),
        ("alignas", "struct alignas(sizeof(NS::g(0))) NAME {};\n", false, "c++17"),
        ("typedef", "typedef decltype(NS::g(0)) NAME;\n", false, "c++17"),
        ("one-typedef-redeclared", "typedef decltype(NS::g(0)) same_t;\n", false, "c++17"),
        ("body-expression", "(void)sizeof(NS::g(0));\n", true, "c++17"),
        ("body-static-assert", "static_assert(sizeof(NS::g(0)) == 4);\n", true, "c++17"),
        ("body-typedef-redeclared", "typedef decltype(NS::g(0)) same_t;\n", true, "c++17"),
        ("body-if-constexpr", "if constexpr (sizeof(NS::g(0)) == 4) {}\n", true, "c++17"),
        (
            "template-body",
            "template <class T> void NAME(T) { (void)sizeof(NS::g(0)); }\n",
            false,
            "c++17",
        ),
        (
            "requires-clause",
            "template <class T> requires (sizeof(NS::g(0)) == 4) void NAME(T);\n",
            false,
            "c++23",
        ),
        ("concept", "template <class T> concept NAME = sizeof(NS::g(0)) == 4;\n", false, "c++23"),
        ("lambda-in-body", "(void)[] { return sizeof(NS::g(0)); };\n", true, "c++17"),
    ] {
        let lib = "namespace legacy { inline int g(int) { return 3; } }\nnamespace other { inline int g(int) { return 4; } }\nnamespace trap { inline int g(int) { return 47; } }\n";
        let mut answers = Vec::new();
        for form in ["twice", "written"] {
            let text = if form == "twice" { "#include \"twice.inc\"\n" } else { header };
            let two = format!(
                "#define NS legacy\n#define NAME one\n{text}#undef NS\n#undef NAME\n#define NS other\n#define NAME two\n{text}"
            );
            let ret = "return legacy::g(0) + other::g(0); }\n";
            let main = if body {
                format!("{lib}int main() {{\n{two}{ret}")
            } else {
                format!("{lib}{two}int main() {{ {ret}")
            };
            let right = main.replace("legacy", "acme");
            let twin = right.replace("NS other", "NS trap");
            let first = right.replace("NS acme", "NS trap");
            let swap = right
                .replace("NS other", "NS TMP")
                .replace("NS acme", "NS other")
                .replace("NS TMP", "NS acme");
            let mut line = Vec::new();
            for (kind, post_main) in
                [("right", &right), ("twin", &twin), ("first", &first), ("swap", &swap)]
            {
                let root = test_root(&format!("zz-r2-op-{name}-{form}-{kind}"));
                let (pre, post) = (root.join("pre"), root.join("post"));
                for (dir, m) in [(&pre, &main), (&post, post_main)] {
                    fs::create_dir_all(dir).unwrap();
                    fs::write(dir.join("twice.inc"), header).unwrap();
                    fs::write(dir.join("m.cpp"), m).unwrap();
                }
                assert_compiled_exits(name, std, &post, 7);
                let (rc, out, _) = run_hand_verify(
                    &root,
                    std,
                    "m.cpp",
                    &pre,
                    &post,
                    Some("relocate legacy => :: acme\n"),
                );
                println!("OPERAND {name} {form} {kind} rc {rc} {:?}", verify_finding_rows(&out));
                line.push(rc);
            }
            answers.push(line);
        }
        println!("OPERAND {name} {answers:?}");
        if answers[0] != answers[1] || answers[0][0] != 0 || answers[0][1..].contains(&0) {
            bad.push(format!("{name}: {answers:?}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
