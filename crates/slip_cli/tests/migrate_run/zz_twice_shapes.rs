//! Review probe: more unguarded headers included twice. The two inclusions
//! often write into ONE entity or ONE scope, so that no namespace tells them
//! apart. `post` is `pre` with `legacy` renamed, plus `swap` applied to main.
use super::*;

struct Shape {
    name: &'static str,
    pre_header: &'static str,
    post_header: &'static str,
    main: &'static str,
    /// Replacements in the post main (after the rename), first match only.
    swap: &'static [(&'static str, &'static str)],
    pre: i32,
    post: i32,
}

const LIB: &str = "\
namespace legacy {
struct A {};
constexpr int f(A) { return 3; }
constexpr int f(long) { return 7; }
constexpr int a() { return 3; }
constexpr int b() { return 4; }
constexpr int c() { return 7; }
template <class T> struct Base { static constexpr int v = 7; };
template <> struct Base<A> { static constexpr int v = 3; };
}
";
const LATER: &str = "\
constexpr int f(long) { return 4; }
template <class T> struct Base { static constexpr int v = 4; };
";

macro_rules! two {
    ($d1:literal, $d2:literal, $tail:literal) => {
        concat!(
            "namespace u {\nusing legacy::Base;\n",
            $d1,
            "\n#include \"twice.inc\"\n",
            "#undef NAME\n#undef Arg\n#undef V\n}\nnamespace w {\nLATER",
            $d2,
            "\n#include \"twice.inc\"\n#undef NAME\n#undef Arg\n#undef V\n}\n",
            $tail
        )
    };
}

const SHAPES: &[Shape] = &[
    Shape {
        name: "body-statement",
        pre_header: "r = r * 10 + f(x);\n",
        post_header: "r = r * 10 + acme::f(x);\n",
        main: "LATERint main() { int r = 0; { legacy::A x;\n#include \"twice.inc\"\n} { long x = 0;\n#include \"twice.inc\"\n} return r; }\n",
        swap: &[],
        pre: 34,
        post: 37,
    },
    Shape {
        name: "body-swap",
        pre_header: "r = r * 10 + V();\n",
        post_header: "r = r * 10 + V();\n",
        main: "int main() { int r = 0;\n#define V legacy::a\n#include \"twice.inc\"\n#undef V\n#define V legacy::b\n#include \"twice.inc\"\nreturn r; }\n",
        swap: &[
            ("acme::b\n", "acme::TMP\n"),
            ("V acme::a\n", "V acme::b\n"),
            ("acme::TMP\n", "acme::a\n"),
        ],
        pre: 34,
        post: 43,
    },
    Shape {
        name: "body-second-becomes-first",
        pre_header: "r = r * 10 + V();\n",
        post_header: "r = r * 10 + V();\n",
        main: "int main() { int r = 0;\n#define V legacy::a\n#include \"twice.inc\"\n#undef V\n#define V legacy::b\n#include \"twice.inc\"\nreturn r; }\n",
        swap: &[("V acme::b\n", "V acme::a\n")],
        pre: 34,
        post: 33,
    },
    Shape {
        name: "body-local-class",
        pre_header: "{ struct L : Base<Arg> {}; r = r * 10 + L::v; }\n",
        post_header: "{ struct L : acme::Base<Arg> {}; r = r * 10 + L::v; }\n",
        main: "LATERint main() { int r = 0; { using legacy::Base; using Arg = legacy::A;\n#include \"twice.inc\"\n} { using Arg = long;\n#include \"twice.inc\"\n} return r; }\n",
        swap: &[],
        pre: 34,
        post: 37,
    },
    Shape {
        name: "body-lambda",
        pre_header: "r = r * 10 + [](auto y) { return f(y); }(x);\n",
        post_header: "r = r * 10 + [](auto y) { return acme::f(y); }(x);\n",
        main: "LATERint main() { int r = 0; { legacy::A x;\n#include \"twice.inc\"\n} { long x = 0;\n#include \"twice.inc\"\n} return r; }\n",
        swap: &[],
        pre: 34,
        post: 37,
    },
    Shape {
        name: "overload-between-same-scope",
        pre_header: "inline int call(Arg x) { return f(x); }\n",
        post_header: "inline int call(Arg x) { return acme::f(x); }\n",
        main: "#define Arg legacy::A\n#include \"twice.inc\"\n#undef Arg\nLATER#define Arg long\n#include \"twice.inc\"\nint main() { return call(legacy::A{}) * 10 + call(0L); }\n",
        swap: &[],
        pre: 34,
        post: 37,
    },
    Shape {
        name: "default-argument",
        pre_header: "inline int NAME(int x = f(Arg{})) { return x; }\n",
        post_header: "inline int NAME(int x = acme::f(Arg{})) { return x; }\n",
        main: "#define Arg legacy::A\n#define NAME one\n#include \"twice.inc\"\n#undef Arg\n#undef NAME\nLATER#define Arg long\n#define NAME two\n#include \"twice.inc\"\nint main() { return one() * 10 + two(); }\n",
        swap: &[],
        pre: 34,
        post: 37,
    },
    Shape {
        name: "base-class-name",
        pre_header: "struct NAME : Base<Arg> {};\n",
        post_header: "struct NAME : acme::Base<Arg> {};\n",
        main: two!(
            "using Arg = legacy::A;\n#define NAME One",
            "using Arg = long;\n#define NAME Two",
            "int main() { return u::One::v * 10 + w::Two::v; }\n"
        ),
        swap: &[],
        pre: 34,
        post: 37,
    },
    Shape {
        name: "dependent-call-in-argument-list",
        pre_header: "template <class T> struct NAME { static constexpr int v = Hold<f(T{})>::v; };\n",
        post_header: "template <class T> struct NAME { static constexpr int v = Hold<acme::f(T{})>::v; };\n",
        main: "template <int N> struct Hold { static constexpr int v = N; };\n#define NAME One\n#include \"twice.inc\"\n#undef NAME\nLATER#define NAME Two\n#include \"twice.inc\"\nint main() { return One<legacy::A>::v * 10 + Two<long>::v; }\n",
        swap: &[],
        pre: 34,
        post: 37,
    },
    Shape {
        name: "alias-template",
        pre_header: "template <class T> using NAME = Base<T>;\n",
        post_header: "template <class T> using NAME = acme::Base<T>;\n",
        main: two!(
            "#define NAME One",
            "#define NAME Two",
            "int main() { return u::One<legacy::A>::v * 10 + w::Two<long>::v; }\n"
        ),
        swap: &[],
        pre: 34,
        post: 37,
    },
    Shape {
        name: "using-declaration-one-scope",
        pre_header: "using NS::g;\n",
        post_header: "using NS::g;\n",
        main: "namespace legacy { inline int g(A) { return 3; } }\nnamespace other { inline int g(long) { return 4; } }\nnamespace trap { inline int g(long) { return 7; } }\nnamespace user {\n#define NS legacy\n#include \"twice.inc\"\n#undef NS\n#define NS other\n#include \"twice.inc\"\ninline int call() { return g(legacy::A{}) * 10 + g(0L); }\n}\nint main() { return user::call(); }\n",
        swap: &[("NS other\n", "NS trap\n")],
        pre: 34,
        post: 37,
    },
    Shape {
        name: "using-directive-one-scope",
        pre_header: "using namespace NS;\n",
        post_header: "using namespace NS;\n",
        main: "namespace legacy { inline int g(A) { return 3; } }\nnamespace other { inline int g(long) { return 4; } }\nnamespace trap { inline int g(long) { return 7; } }\nnamespace user {\n#define NS legacy\n#include \"twice.inc\"\n#undef NS\n#define NS other\n#include \"twice.inc\"\ninline int call() { return g(legacy::A{}) * 10 + g(0L); }\n}\nint main() { return user::call(); }\n",
        swap: &[("NS other\n", "NS trap\n")],
        pre: 34,
        post: 37,
    },
    Shape {
        name: "unnamed-struct",
        pre_header: "struct { int v = V(); } NAME;\n",
        post_header: "struct { int v = V(); } NAME;\n",
        main: "#define NAME one\n#define V legacy::a\n#include \"twice.inc\"\n#undef NAME\n#undef V\n#define NAME two\n#define V legacy::b\n#include \"twice.inc\"\nint main() { return one.v * 10 + two.v; }\n",
        swap: &[("V acme::b\n", "V acme::c\n")],
        pre: 34,
        post: 37,
    },
    Shape {
        name: "explicit-specialization",
        pre_header: "template <> struct S<Arg> { static constexpr int v = f(Arg{}); };\n",
        post_header: "template <> struct S<Arg> { static constexpr int v = acme::f(Arg{}); };\n",
        main: "template <class T> struct S;\n#define Arg legacy::A\n#include \"twice.inc\"\n#undef Arg\nLATER#define Arg long\n#include \"twice.inc\"\nint main() { return S<legacy::A>::v * 10 + S<long>::v; }\n",
        swap: &[],
        pre: 34,
        post: 37,
    },
    Shape {
        name: "namespace-scope-swap",
        pre_header: "inline int NAME() { return V(); }\n",
        post_header: "inline int NAME() { return V(); }\n",
        main: "#define NAME one\n#define V legacy::a\n#include \"twice.inc\"\n#undef NAME\n#undef V\n#define NAME two\n#define V legacy::b\n#include \"twice.inc\"\nint main() { return one() * 10 + two(); }\n",
        swap: &[
            ("V acme::b\n", "V acme::TMP\n"),
            ("V acme::a\n", "V acme::b\n"),
            ("V acme::TMP\n", "V acme::a\n"),
        ],
        pre: 34,
        post: 43,
    },
    Shape {
        name: "anonymous-namespace-lambda-variable",
        pre_header: "namespace { auto NAME = [](auto y) { return f(y); }; }\n",
        post_header: "namespace { auto NAME = [](auto y) { return acme::f(y); }; }\n",
        main: "#define NAME one\n#include \"twice.inc\"\n#undef NAME\nLATER#define NAME two\n#include \"twice.inc\"\nint main() { return one(legacy::A{}) * 10 + two(0L); }\n",
        swap: &[],
        pre: 34,
        post: 37,
    },
    Shape {
        name: "adjacent-nested-directives",
        pre_header: "using namespace legacy::NS;\n",
        post_header: "using namespace acme::NS;\n",
        main: "namespace legacy { namespace p { inline int g(A) { return 3; } } namespace q { inline int g(long) { return 4; } } namespace t { inline int g(long) { return 7; } } }\nnamespace user {\n#define NS p\n#include \"twice.inc\"\n#undef NS\n#define NS q\n#include \"twice.inc\"\ninline int call() { return g(legacy::A{}) * 10 + g(0L); }\n}\nint main() { return user::call(); }\n",
        swap: &[("NS q\n", "NS t\n")],
        pre: 34,
        post: 37,
    },
    Shape {
        name: "adjacent-directives-second-hidden",
        pre_header: "using namespace NS;\n",
        post_header: "using namespace NS;\n",
        main: "namespace other { inline int k() { return 3; } }\nnamespace legacy { inline int g(long) { return 4; } }\nnamespace trap { inline int g(long) { return 7; } }\n#define NS other\n#include \"twice.inc\"\n#undef NS\n#define NS legacy\n#include \"twice.inc\"\nint main() { return k() * 10 + g(0L); }\n",
        swap: &[("NS acme\n", "NS trap\n")],
        pre: 34,
        post: 37,
    },
    Shape {
        name: "dep-member",
        pre_header: "template <class T> struct NAME { static constexpr int v = Hold<f(T{})>::v; };\n",
        post_header: "template <class T> struct NAME { static constexpr int v = Hold<f(T{})>::v; };\n",
        main: "template <int N> struct Hold { static constexpr int v = N; };\nnamespace other { constexpr int f(long) { return 4; } }\nnamespace trap { constexpr int f(long) { return 7; } }\n#define NAME One\n#include \"twice.inc\"\n#undef NAME\nusing other::f;\n#define NAME Two\n#include \"twice.inc\"\nint main() { return One<legacy::A>::v * 10 + Two<long>::v; }\n",
        swap: &[("using other::f;", "using trap::f;")],
        pre: 34,
        post: 37,
    },
    Shape {
        name: "dep-alias",
        pre_header: "template <class T> using NAME = Hold<f(T{})>;\n",
        post_header: "template <class T> using NAME = Hold<f(T{})>;\n",
        main: "template <int N> struct Hold { static constexpr int v = N; };\nnamespace other { constexpr int f(long) { return 4; } }\nnamespace trap { constexpr int f(long) { return 7; } }\n#define NAME One\n#include \"twice.inc\"\n#undef NAME\nusing other::f;\n#define NAME Two\n#include \"twice.inc\"\nint main() { return One<legacy::A>::v * 10 + Two<long>::v; }\n",
        swap: &[("using other::f;", "using trap::f;")],
        pre: 34,
        post: 37,
    },
    Shape {
        name: "dep-base",
        pre_header: "template <class T> struct NAME : Hold<f(T{})> {};\n",
        post_header: "template <class T> struct NAME : Hold<f(T{})> {};\n",
        main: "template <int N> struct Hold { static constexpr int v = N; };\nnamespace other { constexpr int f(long) { return 4; } }\nnamespace trap { constexpr int f(long) { return 7; } }\n#define NAME One\n#include \"twice.inc\"\n#undef NAME\nusing other::f;\n#define NAME Two\n#include \"twice.inc\"\nint main() { return One<legacy::A>::v * 10 + Two<long>::v; }\n",
        swap: &[("using other::f;", "using trap::f;")],
        pre: 34,
        post: 37,
    },
    Shape {
        name: "dep-return",
        pre_header: "template <class T> constexpr Hold<f(T{})> NAME(T) { return {}; }\n",
        post_header: "template <class T> constexpr Hold<f(T{})> NAME(T) { return {}; }\n",
        main: "template <int N> struct Hold { static constexpr int v = N; };\nnamespace other { constexpr int f(long) { return 4; } }\nnamespace trap { constexpr int f(long) { return 7; } }\n#define NAME One\n#include \"twice.inc\"\n#undef NAME\nusing other::f;\n#define NAME Two\n#include \"twice.inc\"\nint main() { return One(legacy::A{}).v * 10 + Two(0L).v; }\n",
        swap: &[("using other::f;", "using trap::f;")],
        pre: 34,
        post: 37,
    },
    Shape {
        name: "dep-variable",
        pre_header: "template <class T> constexpr int NAME = Hold<f(T{})>::v;\n",
        post_header: "template <class T> constexpr int NAME = Hold<f(T{})>::v;\n",
        main: "template <int N> struct Hold { static constexpr int v = N; };\nnamespace other { constexpr int f(long) { return 4; } }\nnamespace trap { constexpr int f(long) { return 7; } }\n#define NAME One\n#include \"twice.inc\"\n#undef NAME\nusing other::f;\n#define NAME Two\n#include \"twice.inc\"\nint main() { return One<legacy::A> * 10 + Two<long>; }\n",
        swap: &[("using other::f;", "using trap::f;")],
        pre: 34,
        post: 37,
    },
    Shape {
        name: "dep-default",
        pre_header: "template <class T, class U = Hold<f(T{})>> struct NAME { static constexpr int v = U::v; };\n",
        post_header: "template <class T, class U = Hold<f(T{})>> struct NAME { static constexpr int v = U::v; };\n",
        main: "template <int N> struct Hold { static constexpr int v = N; };\nnamespace other { constexpr int f(long) { return 4; } }\nnamespace trap { constexpr int f(long) { return 7; } }\n#define NAME One\n#include \"twice.inc\"\n#undef NAME\nusing other::f;\n#define NAME Two\n#include \"twice.inc\"\nint main() { return One<legacy::A>::v * 10 + Two<long>::v; }\n",
        swap: &[("using other::f;", "using trap::f;")],
        pre: 34,
        post: 37,
    },
    Shape {
        name: "dep-local",
        pre_header: "template <class T> int NAME(T) { Hold<f(T{})> h; return h.v; }\n",
        post_header: "template <class T> int NAME(T) { Hold<f(T{})> h; return h.v; }\n",
        main: "template <int N> struct Hold { static constexpr int v = N; };\nnamespace other { constexpr int f(long) { return 4; } }\nnamespace trap { constexpr int f(long) { return 7; } }\n#define NAME One\n#include \"twice.inc\"\n#undef NAME\nusing other::f;\n#define NAME Two\n#include \"twice.inc\"\nint main() { return One(legacy::A{}) * 10 + Two(0L); }\n",
        swap: &[("using other::f;", "using trap::f;")],
        pre: 34,
        post: 37,
    },
    Shape {
        name: "dep-direct",
        pre_header: "template <class T> int NAME(T t) { return f(t); }\n",
        post_header: "template <class T> int NAME(T t) { return f(t); }\n",
        main: "template <int N> struct Hold { static constexpr int v = N; };\nnamespace other { constexpr int f(long) { return 4; } }\nnamespace trap { constexpr int f(long) { return 7; } }\n#define NAME One\n#include \"twice.inc\"\n#undef NAME\nusing other::f;\n#define NAME Two\n#include \"twice.inc\"\nint main() { return One(legacy::A{}) * 10 + Two(0L); }\n",
        swap: &[("using other::f;", "using trap::f;")],
        pre: 34,
        post: 37,
    },
];

fn exits(standard: &str, dir: &Path) -> (i32, i32) {
    let run = |mut cmd: std::process::Command, prog: PathBuf| {
        let out = cmd
            .arg(format!("-std={standard}"))
            .arg("-w")
            .arg("-I")
            .arg(dir)
            .arg(dir.join("m.cpp"))
            .arg("-o")
            .arg(&prog)
            .output()
            .unwrap();
        if !out.status.success() {
            println!(
                "  no build: {}",
                String::from_utf8_lossy(&out.stderr)
                    .lines()
                    .take(3)
                    .collect::<Vec<_>>()
                    .join(" | ")
            );
            return -1;
        }
        proc::program(&prog).status().unwrap().code().unwrap()
    };
    let g = oracle::find_subject(&["g++-13"]).map_or_else(
        || proc::program("g++"),
        |g| {
            let mut c = g.command();
            c.env("PATH", std::env::var_os("PATH").unwrap());
            c
        },
    );
    (run(oracle::oracle().link(), dir.join("pc")), run(g, dir.join("pg")))
}

/// Prints one line per shape, standard and reader, then fails on a wrong
/// image which verifies or a published image which changes the value.
#[test]
fn zz_twice_shapes() {
    let mut wrong = Vec::new();
    for case in SHAPES {
        for standard in STANDARDS {
            let main = format!("{LIB}{}", case.main.replace("LATER", LATER));
            let mut post_main = main.replace("legacy", "acme");
            for (from, to) in case.swap {
                assert!(post_main.contains(from), "{}: {from}", case.name);
                post_main = post_main.replacen(from, to, 1);
            }
            let root = test_root(&format!("zz-tw-{}-{standard}", case.name));
            let (pre, post) = (root.join("pre"), root.join("post"));
            for (dir, h, m) in
                [(&pre, case.pre_header, &main), (&post, case.post_header, &post_main)]
            {
                fs::create_dir_all(dir).unwrap();
                fs::write(dir.join("twice.inc"), h).unwrap();
                fs::write(dir.join("m.cpp"), m).unwrap();
            }
            let (a, b) = (exits(standard, &pre), exits(standard, &post));
            println!("SHAPE {} {standard} pre {a:?} post {b:?}", case.name);
            if a.0 != case.pre
                || b.0 != case.post
                || (a.1 != -1 && a.1 != case.pre)
                || (b.1 != -1 && b.1 != case.post)
            {
                wrong.push(format!("{} {standard}: values {a:?} {b:?}", case.name));
            }
            let (rc, out, err) = run_hand_verify(
                &root,
                standard,
                "m.cpp",
                &pre,
                &post,
                Some("relocate legacy => :: acme\n"),
            );
            println!("  verify rc {rc} rows {:?}", verify_finding_rows(&out));
            if rc == 0 || !out.contains("outcome_verdict not_verified") {
                wrong.push(format!("{} {standard}: VERIFIED\n{out}{err}", case.name));
            }
            for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS_LIMITED)] {
                let tag = format!("zz-tw-{}-{mode}-{standard}", case.name);
                let run = wp571_probe(standard, &tag, &main, case.pre_header, options);
                let (stop, empty, values) = run;
                println!("  {mode} stop {stop} published {} values {values:?}", !empty);
                if values.0 != values.1 {
                    wrong.push(format!("{tag}: PUBLISHED WRONG {values:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

fn wp571_probe(
    standard: &str,
    tag: &str,
    main: &str,
    header: &str,
    options: &[&str],
) -> (String, bool, (i32, i32)) {
    let (run, [x, y]) = wp571_split::migrate_values(
        standard,
        tag,
        main,
        &[("twice.inc", header)],
        "",
        options,
        None,
    );
    (run.stop().to_string(), run.patch.is_empty(), (x.0, y.0))
}

/// Which byte offsets of `twice.inc` have two locations with two readings,
/// for each program of the table under test.
#[test]
fn zz_twice_offsets() {
    let dump = |tag: &str, header: &str, main: &str| {
        let files = [("twice.inc", header), ("m.cpp", main)];
        let snippet = Snippet { files: &files, main: "m.cpp", include: &[""], std: "c++17" };
        let extra = Extra { args: &[], target: None, ..Default::default() };
        parse_with_tables(&snippet, &extra, |p| {
            let mut at: BTreeMap<u32, Vec<String>> = BTreeMap::new();
            for (id, row) in p.ast.written_refs.iter() {
                let loc = p.sm.expansion_loc(row.range.lo);
                let Some((fid, off)) = p.sm.offset_of(loc) else { continue };
                if !p.path(fid).is_some_and(|x| x.ends_with("twice.inc")) {
                    continue;
                }
                let inc = p.sm.offset_of(p.sm.include_loc(loc)).map(|(_, o)| o);
                let defs = p
                    .ast
                    .written_refs
                    .found_at_definition(id)
                    .map(|fs| fs.decls.iter().map(|d| d.decl).collect::<Vec<_>>());
                at.entry(off).or_default().push(format!(
                    "loc {loc:?} inc {inc:?} entity {:?} found {:?} def {defs:?} how {:?}",
                    row.entity, row.found, row.how
                ));
            }
            println!("PROGRAM {tag}");
            for (off, rows) in at {
                let text: String = header[off as usize..].chars().take(16).collect();
                println!("  @{off} {text:?}");
                for r in rows {
                    println!("      {r}");
                }
            }
        })
        .unwrap();
    };
    for c in PUBLISHED_CASES {
        dump(&format!("pub {}", c.name), c.header, c.main);
    }
    for c in ENGINE_REFUSED_CASES {
        dump(&format!("ref {}", c.name), c.header, c.main);
    }
    for c in WRONG_TWIN_CASES {
        dump(&format!("twin {}", c.name), c.pre_header, c.pre_main);
    }
}

/// The engine rows of the table with the brief's `--judge-rounds 40` (the
/// table's runs pass 5).
#[test]
fn zz_twice_forty_rounds() {
    for c in ENGINE_REFUSED_CASES {
        for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS_LIMITED)] {
            let root = test_root(&format!("zz-forty-{}-{mode}", c.name));
            let s = wp438_judge::run_configured(
                &root,
                "40",
                c.main,
                "",
                &[("twice.inc", c.header)],
                options,
                |db| {
                    let raw = fs::read_to_string(db).unwrap();
                    fs::write(db, raw.replace("-std=c++20", "-std=c++17")).unwrap();
                },
            );
            println!("FORTY {} {mode} stop {:?}", c.name, get_str(&s, "stop"));
            println!("   {:?}", rows(&s, "units"));
            println!("{}", fs::read_to_string(root.join("final.patch")).unwrap_or_default());
        }
    }
}

/// Control: both inclusions name the SAME `legacy` entities, so no name of the
/// migration reads differently. The table's proof of "two differing readings"
/// must fail here, or it does not tell a real program from two textual copies.
#[test]
fn zz_twice_proof_rejects_textual_copies() {
    let mut passed = Vec::new();
    for (name, header) in [
        ("alias-template", "template <class T> using Pick = Wrap<T>;\n"),
        ("default-argument", "inline int pick(int x = def_val()) { return x; }\n"),
        ("ordinary-vs-adl", "inline int call(int x) { return f(x); }\n"),
        (
            "base-class",
            "struct Derived : Wrap<int> { int get() const { return v; } };\ninline int use_derived() { return Derived{}.get(); }\n",
        ),
        (
            "dependent-call",
            "template <class T> struct Box { static constexpr int val = Hold<f(T{})>::v; };\n",
        ),
    ] {
        let main = "template <int N> struct Hold { static constexpr int v = N; };\nnamespace legacy { template <class T> struct Wrap { static constexpr int v = 3; }; inline int def_val() { return 3; } constexpr int f(int) { return 3; } }\nusing namespace legacy;\nnamespace ns1 {\n#include \"twice.inc\"\n}\nnamespace ns2 {\n#include \"twice.inc\"\n}\nint main() {}\n";
        let ok = std::panic::catch_unwind(|| {
            assert_frontend_has_two_differing_readings_at_one_offset(name, "c++17", header, main);
        });
        if ok.is_ok() {
            passed.push(name);
        }
    }
    assert!(passed.is_empty(), "the proof accepts textual copies: {passed:?}");
}

/// The two directives written out, or with a declaration between them,
/// against the header included twice in a row.
#[test]
fn zz_twice_adjacent_directive_controls() {
    let lib = "namespace legacy { struct A {}; namespace p { inline int g(A) { return 3; } } namespace q { inline int g(long) { return 4; } } }\nnamespace user {\n";
    let tail = "inline int call() { return g(legacy::A{}) * 10 + g(0L); }\n}\nint main() { return user::call(); }\n";
    let inc = "#include \"twice.inc\"\n";
    let header = "using namespace legacy::NS;\n";
    for (name, body) in [
        ("written-out", "using namespace legacy::p;\nusing namespace legacy::q;\n".to_string()),
        ("macro-written-out", "#define NS p\nusing namespace legacy::NS;\n#undef NS\n#define NS q\nusing namespace legacy::NS;\n".to_string()),
        ("adjacent", format!("#define NS p\n{inc}#undef NS\n#define NS q\n{inc}")),
        ("declaration-between", format!("#define NS p\n{inc}#undef NS\nint between;\n#define NS q\n{inc}")),
    ] {
        for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS_LIMITED)] {
            let used = body.contains("twice.inc");
            let main = format!("{lib}{body}{}{tail}", if used { "" } else { inc });
            let header = if used { header } else { "int unused;\n" };
            let run = migrate_at(
                "c++17", &format!("zz-adj-{name}-{mode}"), &main, &[("twice.inc", header)], "", options, None,
            );
            println!("ADJ {name} {mode} {} published {}", run.stop(), !run.patch.is_empty());
            println!("ADJOUT {}", fs::read_to_string(run.root.join("stdout")).unwrap());
        }
    }
}

/// Names which only a type or a constant holds: the image keeps every value,
/// type and exit code, and only the second inclusion's written name denotes
/// another function. The written-reference rows are the only witness.
#[test]
fn zz_twice_operand_only_rows() {
    let mut wrong = Vec::new();
    for (name, header) in [
        ("decltype", "inline decltype(NS::g(0)) NAME() { return 3; }\n"),
        ("alias-argument", "using NAME = Hold<sizeof(NS::g(0))>;\n"),
        ("base-argument", "struct NAME : Hold<sizeof(NS::g(0))> {};\n"),
        ("array-bound", "extern char NAME[sizeof(NS::g(0))];\n"),
    ] {
        for standard in STANDARDS {
            let pre_main = "template <unsigned long N> struct Hold { static constexpr int v = N; };\nnamespace legacy { inline int g(int) { return 3; } }\nnamespace other { inline int g(int) { return 4; } }\nnamespace trap { inline int g(int) { return 47; } }\n#define NS legacy\n#define NAME one\n#include \"twice.inc\"\n#undef NS\n#undef NAME\n#define NS other\n#define NAME two\n#include \"twice.inc\"\nint main() { return legacy::g(0) + other::g(0); }\n";
            let right = pre_main.replace("legacy", "acme");
            let twin = right.replace("NS other", "NS trap");
            let mut answers = Vec::new();
            for (kind, post_main) in [("right", &right), ("twin", &twin)] {
                let root = test_root(&format!("zz-op-{name}-{kind}-{standard}"));
                let (pre, post) = (root.join("pre"), root.join("post"));
                for (dir, m) in [(&pre, pre_main), (&post, post_main.as_str())] {
                    fs::create_dir_all(dir).unwrap();
                    fs::write(dir.join("twice.inc"), header).unwrap();
                    fs::write(dir.join("m.cpp"), m).unwrap();
                }
                assert_eq!((exits(standard, &pre), exits(standard, &post)), ((7, 7), (7, 7)));
                let (rc, out, _) = run_hand_verify(
                    &root,
                    standard,
                    "m.cpp",
                    &pre,
                    &post,
                    Some("relocate legacy => :: acme\n"),
                );
                println!(
                    "OPERAND {name} {kind} {standard} rc {rc} {:?}",
                    verify_finding_rows(&out)
                );
                answers.push(rc);
            }
            if answers[0] != 0 || answers[1] == 0 {
                wrong.push(format!("{name} {standard}: right, twin = {answers:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What each run over the sources of the wrong twins ends with: the table
/// checks only the exit code of an image, if there is one.
#[test]
fn zz_twice_twin_runs_reported() {
    for case in WRONG_TWIN_CASES {
        for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS_LIMITED)] {
            let run = migrate_at(
                "c++17",
                &format!("zz-twin-{}-{mode}", case.name),
                case.pre_main,
                &[("twice.inc", case.pre_header)],
                "",
                options,
                None,
            );
            println!(
                "TWIN {} {mode} {} published {} header edited {}",
                case.name,
                run.stop(),
                !run.patch.is_empty(),
                run.patch.contains("+++ twice.inc")
            );
        }
    }
}

/// The simplest form: one directive, the same reading in both inclusions, and
/// the same two namespaces written out.
#[test]
fn zz_twice_plain_directive() {
    let lib = "namespace legacy { inline int g() { return 3; } }\n";
    let inc = "#include \"twice.inc\"\n";
    let tail = "int main() { return ns1::h() + ns2::h(); }\n";
    for (name, d1, d2, header) in [
        ("twice", inc, inc, "using namespace legacy;\n"),
        ("once", inc, "using namespace legacy;\n", "using namespace legacy;\n"),
    ] {
        for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS_LIMITED)] {
            let main = format!(
                "{lib}namespace ns1 {{\n{d1}inline int h() {{ return g(); }}\n}}\nnamespace ns2 {{\n{d2}inline int h() {{ return g(); }}\n}}\n{tail}"
            );
            let run = migrate_at(
                "c++17",
                &format!("zz-plain-{name}-{mode}"),
                &main,
                &[("twice.inc", header)],
                "",
                options,
                None,
            );
            println!("PLAIN {name} {mode} {} published {}", run.stop(), !run.patch.is_empty());
            println!(
                "PLAINOUT {}",
                fs::read_to_string(run.root.join("summary.json"))
                    .unwrap()
                    .split("map_failure")
                    .nth(1)
                    .unwrap_or("")
                    .chars()
                    .take(160)
                    .collect::<String>()
            );
        }
    }
}
