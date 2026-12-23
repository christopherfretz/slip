//! WP-631: an image in which an instantiated class defines a friend that is
//! declared outside it too. The move makes the call of `hit` consider
//! `acme::hit`, whose parameter's class is instantiated for that and defines
//! `flag` before `late` is initialized: 7 becomes 50. In the second program
//! a candidate of `acme::f` that is not chosen instantiates the class in the
//! moved image alone, and the weak `flag` is then defined: 7 becomes 50. No
//! mode publishes either.
use super::wp438_judge::run_with_standard;
use super::*;

const DEP: &str = "struct Tag { friend constexpr int flag(Tag); };
template <class T> struct Inj { friend constexpr int flag(Tag) { return 1; } };
namespace legacy { }
namespace acme { inline int hit(const Inj<int>&) { return 1; } }
struct A { template <class T> A(T) { } };
inline int hit(A) { return 0; }
";
const SOURCE: &str = "#include \"dep/inj.h\"
namespace legacy { struct E { int v; }; }
int x = hit(legacy::E{});
extern int late; int look() { return late; }
int early = look();
int late = flag(Tag{});
int z = sizeof(Inj<int>);
int main() { return early == 0 ? 7 : 50; }
";

const WEAK_DEP: &str = "__attribute__((weak)) int flag(int);
template <class T> struct Inj { friend int flag(int) { return 50; } };
namespace legacy { }
namespace acme { template <class T> inline auto g() { (void)sizeof(Inj<T>); return 0; }
template <class T> auto f(T, long) -> decltype(g<T>()) { return 50; } }
";
const WEAK: &str = "#include \"dep/inj.h\"
namespace legacy { struct E { int v; }; inline int f(E, short) { return 7; }
template <class T> int h(T t) { return f(t, 0); } }
int r = legacy::h(legacy::E{});
int main() { return flag ? flag(0) : 7; }
";

#[test]
fn wp631_no_mode_publishes_a_friend_defined_by_an_instantiation() {
    no_mode_publishes("friend", DEP, SOURCE, "flag(Tag)");
}

#[test]
fn wp631_no_mode_publishes_a_friend_that_one_image_has_alone() {
    no_mode_publishes("weak", WEAK_DEP, WEAK, "flag(int)");
}

fn no_mode_publishes(name: &str, dep: &str, source: &str, friend: &str) {
    for std in ["c++17", "c++20", "c++23"] {
        for (mode, options) in [("ordinary", &[][..]), ("ladders", &["--site-ladders"][..])] {
            let root = test_root(&format!("wp631-{name}-{mode}-{}", &std[3..]));
            let summary =
                run_with_standard(&root, "", source, "", &[("dep/inj.h", dep)], options, std);
            let patch = fs::read_to_string(root.join("final.patch")).unwrap();
            assert!(patch.is_empty(), "{mode} {std}\n{patch}");
            let rows: Vec<_> = rounds_of(&summary)
                .iter()
                .filter_map(|r| r.get("publication")?.get("unplaced")?.as_array())
                .flatten()
                .collect();
            // The ladders can refuse the site before the gate sees the image;
            // the evidence of their blame then has the cause.
            let blamed = format!("{summary:?}").contains("unaccounted effects/injected-friend");
            assert!(!rows.is_empty() || (mode == "ladders" && blamed), "{mode} {std}: {summary:?}");
            for row in rows {
                assert!(get_str(row, "main").unwrap().ends_with("/m.cpp"), "{row:?}");
                assert_eq!(get_str(row, "finding"), Some("side_effect_unplaced"));
                assert!(get_str(row, "name").unwrap().contains(friend), "{row:?}");
                assert_eq!(get_str(row, "cause"), Some("unaccounted effects/injected-friend"));
            }
        }
    }
}

/// `flag` has no definition until something asks for `K<int>`; the check asks
/// for it, for `acme::touch`, once `legacy::E` is in `acme`.
const EARLIER: &str = "struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int touch(...);
namespace acme { int touch(const K<int>&); }
";
const CHECK: &str = "static_assert(sizeof(touch(legacy::E{})) == 4);\n";
const E: &str = "namespace legacy { struct E { int v; }; }\n";

struct Reader {
    name: &'static str,
    /// The compiled file, and a header it reads beside `dep/inj.h`.
    source: String,
    header: Option<String>,
    clang: (i32, i32),
    /// Where g++ sees a difference too.
    gcc: Option<(i32, i32)>,
}

/// Eight programs that tell by `__builtin_constant_p` whether `flag` is
/// defined: no code at start-up is needed to go wrong. Then a right one, a
/// known refusal with the cause `effects/injected-friend`, and a wrong one whose edit is
/// in a header alone.
fn readers() -> Vec<Reader> {
    let wrong = (7, 50);
    let reader = |name: &'static str, body: &str, main: &str, clang, gcc| Reader {
        name,
        source: format!(
            "#include \"dep/inj.h\"\n{E}{CHECK}{}\nint z = sizeof(K<int>);\n\
             int main() {{ {main} }}\n",
            body.replace("KNOWN", "__builtin_constant_p(flag(Tag{}))")
        ),
        header: None,
        clang,
        gcc,
    };
    let pointer = |other: &str| {
        format!(
            "extern \"C\" int s1() {{ return 7; }}\nextern \"C\" int s2() {{ return {other}; }}\n\
             inline int (*const pf)() = KNOWN ? s2 : s1;"
        )
    };
    let at_run_time = "return g() ? 50 : 7;";
    let constant = "constexpr int c = g(); return c ? 50 : 7;";
    let closure = "inline auto g = [] { return KNOWN; };";
    let function = "constexpr int g() { return KNOWN; }";
    let mut all = vec![
        reader("pointer", &pointer("50"), "return pf();", wrong, Some(wrong)),
        reader(
            "capture",
            "inline auto g = [x = KNOWN] { return x; };",
            at_run_time,
            wrong,
            Some(wrong),
        ),
        reader("closure", closure, constant, wrong, None),
        reader("closure_run", closure, at_run_time, wrong, None),
        reader("function", function, constant, wrong, None),
        reader("function_run", function, at_run_time, wrong, None),
        reader(
            "member",
            "struct M { static constexpr int g() { return KNOWN; } };",
            "constexpr int c = M::g(); return c ? 50 : 7;",
            wrong,
            None,
        ),
        reader(
            "instantiation",
            "template <class> constexpr int g() { return KNOWN; }\ntemplate int g<int>();",
            "constexpr int c = g<int>(); return c ? 50 : 7;",
            wrong,
            None,
        ),
        reader("right", &pointer("7"), "return pf();", (7, 7), Some((7, 7))),
    ];
    let mut header = reader("header", &pointer("50"), "return pf();", wrong, Some(wrong));
    header.source = header.source.replace(&format!("{E}{CHECK}"), "#include \"header.h\"\n");
    header.header = Some(format!("{E}{CHECK}"));
    all.push(header);
    all
}

/// Builds and runs the program of `units` in `dir`.
fn exit(root: &Path, dir: &str, units: &[&str], compiler: std::process::Command, std: &str) -> i32 {
    let program = root.join(format!("{dir}.out"));
    let mut c = compiler;
    c.env("TMPDIR", root).current_dir(root.join(dir));
    // The driver of g++ looks for the linker on PATH.
    c.env("PATH", std::env::var_os("PATH").unwrap());
    c.args([&format!("-std={std}"), "-w", "-o"]).arg(&program).args(units);
    let out = c.output().unwrap();
    assert!(out.status.success(), "{units:?} {std}: {}", String::from_utf8_lossy(&out.stderr));
    proc::program(program).output().unwrap().status.code().unwrap()
}

#[test]
fn wp631_no_mode_publishes_a_friend_that_a_builtin_sees_earlier() {
    let readers = readers();
    let mut files = vec![("dep/inj.h".to_owned(), EARLIER.to_owned())];
    for r in &readers {
        files.push((format!("{}.cpp", r.name), r.source.clone()));
        files.extend(r.header.as_ref().map(|text| (format!("{}.h", r.name), text.clone())));
    }
    let given: Vec<_> = files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    for std in ["c++17", "c++20", "c++23"] {
        for (mode, options) in [("ordinary", &[][..]), ("ladders", &["--site-ladders"][..])] {
            let root = test_root(&format!("wp631-builtin-{mode}-{}", &std[3..]));
            let main = "int main() { return 7; }\n";
            let summary = run_with_standard(&root, "", main, "", &given, options, std);
            let patch = fs::read_to_string(root.join("final.patch")).unwrap();
            let published: Vec<_> = readers
                .iter()
                .map(|r| r.name)
                .filter(|name| {
                    ["cpp", "h"].iter().any(|end| patch.contains(&format!("+++ {name}.{end}")))
                })
                .collect();
            assert!(published.is_empty(), "{mode} {std}: published {published:?}\n{patch}");
            assert!(patch.is_empty(), "{mode} {std}\n{patch}");
            assert_eq!(refused(&summary, mode), readers.len(), "{mode} {std}: {summary:?}");
        }
    }
}

/// How many readers a run refuses for the friend, each with the cause: by the
/// gate, or before it by the blame of the site ladders.
fn refused(summary: &Value, mode: &str) -> usize {
    let list = |v: &Value, path: &[&str]| -> Vec<Value> {
        let end = path.iter().try_fold(v, |v, key| get_field(v, key));
        end.and_then(Value::as_array).map(<[Value]>::to_vec).unwrap_or_default()
    };
    let cause = Some("unaccounted effects/injected-friend");
    let mut readers = std::collections::BTreeSet::new();
    for round in rounds_of(summary) {
        if mode == "ordinary" {
            for row in list(round, &["publication", "unplaced"]) {
                assert_eq!(get_str(&row, "finding"), Some("side_effect_unplaced"), "{row:?}");
                assert_eq!(get_str(&row, "cause"), cause, "{row:?}");
                readers.insert(get_str(&row, "main").unwrap().to_owned());
            }
            continue;
        }
        for row in list(round, &["site_ladders", "blame"]) {
            for row in list(&row, &["refutations"]) {
                let after = get_field(&row, "evidence").and_then(|e| get_field(e, "post")).unwrap();
                assert_eq!(get_str(after, "what"), cause, "{row:?}");
                readers.insert(get_str(&row, "reader").unwrap().to_owned());
            }
        }
    }
    readers.len()
}

#[test]
fn wp631_the_values_of_a_friend_that_a_builtin_sees_earlier() {
    let gcc = oracle::find_subject(&["g++", "g++-14"]);
    if gcc.is_none() {
        eprintln!("SKIP the g++ half: no g++ on PATH");
    }
    let root = test_root("wp631-builtin-values");
    for r in readers() {
        for (dir, moved) in [("before", false), ("after", true)] {
            let text = |t: &str| if moved { t.replace("legacy", "acme") } else { t.to_owned() };
            fs::create_dir_all(root.join(dir).join("dep")).unwrap();
            fs::write(root.join(dir).join("dep/inj.h"), EARLIER).unwrap();
            fs::write(root.join(dir).join(format!("{}.cpp", r.name)), text(&r.source)).unwrap();
            if let Some(header) = &r.header {
                fs::write(root.join(dir).join(format!("{}.h", r.name)), text(header)).unwrap();
            }
        }
        let main = format!("{}.cpp", r.name);
        for std in ["c++17", "c++20", "c++23"] {
            let exits = |compiler: &dyn Fn() -> std::process::Command| {
                let run = |dir| exit(&root, dir, &[&main], compiler(), std);
                (run("before"), run("after"))
            };
            assert_eq!(exits(&|| oracle::oracle().link()), r.clang, "{} {std}", r.name);
            if let (Some(gcc), Some(want)) = (&gcc, r.gcc) {
                assert_eq!(exits(&|| gcc.command()), want, "{} {std}", r.name);
            }
        }
    }
}

/// A reader of the friend that reads no edited file is the program it was
/// (`spec/verify.md` §5.5), and holds no other reader back.
#[test]
fn wp631_a_reader_that_does_not_change_is_not_refused() {
    let dep = "struct Tag { friend constexpr int flag(Tag); };
template <class T> struct Inj { friend constexpr int flag(Tag) { return 1; } };
";
    let reader = "#include \"dep/inj.h\"\nint z = sizeof(Inj<int>);\n";
    let main = "int b(); int main() { return 6 + b(); }\n";
    only_b_moves("unchanged", main, &[("dep/inj.h", dep), ("a.cpp", reader), ("b.cpp", MOVER)]);
}

/// The wrong program with its edit in a header. The header keeps its text, for
/// its other reader too; what the refused reader does not read moves. The
/// program with the refused reader linked in keeps its value.
#[test]
fn wp631_a_refused_reader_takes_the_files_it_reads_with_it() {
    let source = SOURCE.replace(E, "#include \"e.h\"\n").replace("int main()", "int a()");
    let main = "int a(); int b(); int o(); int main() { return a() + b() - o(); }\n";
    let other = "#include \"e.h\"\nint o() { return legacy::E{1}.v; }\n";
    only_b_moves(
        "withdrawn",
        main,
        &[("dep/inj.h", DEP), ("e.h", E), ("a.cpp", &source), ("o.cpp", other), ("b.cpp", MOVER)],
    );
}

const MOVER: &str =
    "namespace legacy { struct B { int v; }; }\nint b() { return legacy::B{1}.v; }\n";

/// Of `main` and `files` the run moves `b.cpp` alone, and the program that
/// all of them make returns 7 before and after, with clang and with g++.
fn only_b_moves(name: &str, main: &str, files: &[(&str, &str)]) {
    let gcc = oracle::find_subject(&["g++", "g++-14"]);
    if gcc.is_none() {
        eprintln!("SKIP the g++ half of {name}: no g++ on PATH");
    }
    for std in ["c++17", "c++20", "c++23"] {
        for (mode, options) in [("ordinary", &[][..]), ("ladders", &["--site-ladders"][..])] {
            let root = test_root(&format!("wp631-{name}-{mode}-{}", &std[3..]));
            let summary = run_with_standard(&root, "", main, "", files, options, std);
            let patch = fs::read_to_string(root.join("final.patch")).unwrap();
            assert!(patch.contains("+++ b.cpp"), "{mode} {std}: {summary:?}");
            assert_eq!(patch.matches("+++ ").count(), 1, "{mode} {std}\n{patch}");
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
            let mut units: Vec<_> = files.iter().map(|f| f.0).collect();
            units.retain(|path| Path::new(path).extension().is_some_and(|e| e == "cpp"));
            units.push("m.cpp");
            let returned = || {
                let clang = exit(&root, "src", &units, oracle::oracle().link(), std);
                (clang, gcc.as_ref().map(|gcc| exit(&root, "src", &units, gcc.command(), std)))
            };
            let before = returned();
            let mut apply = proc::tool("patch");
            apply.args(["-s", "-p0", "-d"]).arg(root.join("src"));
            let status = apply.arg("-i").arg(root.join("final.patch")).status().unwrap();
            assert!(status.success(), "{mode} {std}\n{patch}");
            let seven = (7, gcc.as_ref().map(|_| 7));
            assert_eq!((before, returned()), (seven, seven), "{mode} {std}\n{patch}");
        }
    }
}
