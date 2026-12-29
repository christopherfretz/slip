//! Ten programs that the judged engine (`--judged-control`) publishes without
//! the finding `side_effect_unplaced`, although the move changes them: 7
//! becomes 50. The destination adds `acme::hit`, whose parameter's class is
//! instantiated for the call or the check, and that defines `flag` earlier.
//! No other finding holds them. They are refused for the friend, by the
//! engine and by the site ladders.
//!
//! They are programs of `tests/verify/injected_friend.rs` and its `checks`,
//! which have their exits with clang and g++ and what `slip verify` says. The
//! five with a guide are written here again: only here does a test show that
//! the engine does not publish them.

use super::super::wp636_stays::{causes, first_rejection};
use super::*;

const MODES: [(&str, &[&str]); 2] =
    [("engine", &["--judged-control", "--judge-rounds", "10"]), ("ladders", &["--site-ladders"])];
const STANDARDS: [&str; 2] = ["c++20", "c++23"];

/// The value shows in the order of start-up, or in what the compiler finds
/// constant. With the second g++ gives 7 before and after the move.
const INIT: &str = "extern int late; int look() { return late; }
int early = look();
int late = flag(Tag{});
int z = sizeof(Inj<int>);
int main() { return early == 0 ? 7 : 50; }
";
const BUILTIN: &str = "int main() { return __builtin_constant_p(flag(Tag{})) ? 50 : 7; }\n";

struct Moved {
    name: &'static str,
    header: String,
    source: String,
}

fn programs() -> Vec<Moved> {
    const TAKES: &str = "inline int hit(const Inj<int>&) { return 1; }";
    const ANY: &str =
        "struct A { template <class T> A(T) { } };\ninline int hit(A) { return 0; }\n";
    const PLUS: &str = "struct A { template <class T> A(T) { } };
inline int operator+(A, int) { return 0; }
";
    const HOLDS: &str = "template <class T> concept S = requires (T t) { hit(t); };
struct B { }; inline int hit(B) { return 0; }
";
    const DERIVED: &str = "namespace legacy { struct E : B { int v; }; }\n";
    let program = |name, acme: &str, rest: &str, moved: &str, asks: &str, reader: &str| Moved {
        name,
        header: format!(
            "struct Tag {{ friend constexpr int flag(Tag); }};
template <class T> struct Inj {{ friend constexpr int flag(Tag) {{ return 1; }} }};
{rest}namespace legacy {{ }}
namespace acme {{ {acme} }}
"
        ),
        source: format!("#include \"dep/inj.h\"\n{moved}{asks}\n{reader}"),
    };
    let call = "int x = hit(legacy::E{});";
    let check = "static_assert(S<legacy::E>);";
    let mut all = vec![
        Moved { name: "call_init", header: DEP.to_owned(), source: SOURCE.to_owned() },
        program("call_builtin", TAKES, ANY, E, call, BUILTIN),
        program(
            "operator_init",
            "inline int operator+(const Inj<int>&, int) { return 1; }",
            PLUS,
            E,
            "int x = legacy::E{} + 1;",
            INIT,
        ),
        program("check_init", TAKES, HOLDS, DERIVED, check, INIT),
        program("check_builtin", TAKES, HOLDS, DERIVED, check, BUILTIN),
    ];
    // The constraint of a deduction guide asks. Its value is the same after
    // the move.
    for (name, asks) in [
        ("guide_call", "requires { hit(T{}); }"),
        ("guide_nested", "requires { requires sizeof(hit(T{})) == 4; }"),
        ("guide_noexcept", "noexcept(hit(T{})) || true"),
        ("guide_size", "sizeof(hit(T{})) == sizeof(int)"),
        ("guide_value", "hit(T{}) == 1"),
    ] {
        let guide = format!(
            "struct B {{ }}; constexpr int hit(const B&) {{ return 1; }}
template <class T> struct G {{ template <class U> G(U) {{ }} }};
template <class T> G(T, int) -> G<int>;
template <class T> requires ({asks}) G(T) -> G<int>;
"
        );
        let takes = "constexpr int hit(const Inj<int>&) { return 1; }";
        let x = "using X = decltype(G(legacy::E{}));";
        all.push(program(name, takes, &guide, DERIVED, x, INIT));
    }
    all
}

#[test]
fn wp631_the_engine_publishes_no_friend_that_is_defined_earlier() {
    let _back_out = back_out::back_out();
    for (mode, options) in MODES {
        for std in STANDARDS {
            let (mut published, mut refused_for_it) = (Vec::new(), Vec::new());
            for p in programs() {
                let root = test_root(&format!("wp631-{}-{mode}-{}", p.name, &std[3..]));
                let files = [("dep/inj.h", &*p.header)];
                let summary = run_with_standard(&root, "", &p.source, "", &files, options, std);
                if !fs::read_to_string(root.join("final.patch")).unwrap().is_empty() {
                    published.push(p.name);
                    continue;
                }
                if mode == "engine" {
                    // The class stays for it, and nothing is left to move (WP-636).
                    let stop = get_str(&summary, "stop_reason");
                    assert_eq!(stop, Some("base_verified"), "{}", p.name);
                    // Where the built-in asks, the image after the move alone
                    // has the friend, which is a row too (WP-609).
                    let kinds: &[&str] = if p.name.ends_with("_builtin") {
                        &["DerivedOnlyPost", "SideEffectUnplaced"]
                    } else {
                        // Kiln finds `late` constant after the move alone (Kiln WP-5584).
                        &["DerivedChanged", "SideEffectUnplaced"]
                    };
                    let stay = STAY.replace("SideEffectUnplaced", kinds[0]);
                    assert_eq!(causes(&root, &summary), [stay], "{} {std}", p.name);
                    let found: Vec<_> =
                        kinds.iter().map(|k| format!("m.cpp: finding: {k}")).collect();
                    assert_eq!(first_rejection(&summary), found, "{} {std}", p.name);
                }
                if refused(&summary, mode) == 1 {
                    refused_for_it.push(p.name);
                }
            }
            assert!(published.is_empty(), "{mode} {std}: published {published:?}");
            let all: Vec<_> = programs().iter().map(|p| p.name).collect();
            assert_eq!(refused_for_it, all, "{mode} {std}");
        }
    }
}

/// Why the class whose move brings the friend stays.
const STAY: &str = "finding: SideEffectUnplaced: all of m.cpp: legacy::E";

/// The engine publishes the edits when the reader of the friend reads none of
/// them. If that reader is refused, its own class stays, and the file that is
/// independent of it moves (WP-636). In `step` the first spelling, `acme::f`,
/// finds a template that asks for the class, so only that image has the
/// friend. The next spelling, `::acme::f`, does not, and is published.
#[test]
fn wp631_the_engine_and_a_reader_with_a_friend() {
    let _back_out = back_out::back_out();
    let gcc = oracle::find_subject(&["g++", "g++-14"]);
    if gcc.is_none() {
        eprintln!("SKIP the g++ half: no g++ on PATH");
    }
    let dep = &DEP[..DEP.find("namespace legacy").unwrap()];
    let two = "int a(); int b(); int main() { return a() + b() - 1; }\n";
    let reader = SOURCE.replace("int main()", "int a()");
    let unread = reader.replace(E, "").replace("int x = hit(legacy::E{});", "");
    let step = "#include \"dep/inj.h\"
namespace legacy { inline int f(int) { return 7; } }
namespace sub {
namespace acme { template <class T> int f(T) { return sizeof(Inj<T>) + 49; } }
int g() { return legacy::f(1); }
}
int main() { return sub::g(); }
";
    let unchanged = [("dep/inj.h", dep), ("a.cpp", &unread), ("b.cpp", MOVER)];
    let reached = [("dep/inj.h", DEP), ("a.cpp", &reader), ("b.cpp", MOVER)];
    let stepped = [("dep/inj.h", dep)];
    for std in ["c++17", "c++20", "c++23"] {
        for (name, main, files, units, edited, friend) in [
            ("unchanged", two, &unchanged[..], &["a.cpp", "b.cpp", "m.cpp"][..], "b.cpp", false),
            ("reached", two, &reached, &["a.cpp", "b.cpp", "m.cpp"], "b.cpp", true),
            ("step", step, &stepped, &["m.cpp"], "m.cpp", true),
        ] {
            let root = test_root(&format!("wp631-engine-{name}-{}", &std[3..]));
            let summary = run_with_standard(&root, "", main, "", files, MODES[0].1, std);
            let patch = fs::read_to_string(root.join("final.patch")).unwrap();
            let files: Vec<_> = patch.lines().filter_map(|l| l.strip_prefix("+++ ")).collect();
            assert_eq!(files.join(" "), edited, "{name} {std}\n{patch}");
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{name} {std}");
            let named = format!("{summary:?}").contains("effects/injected-friend");
            assert_eq!(named, friend, "{name} {std}: {summary:?}");
            // As in the test above: `late` is constant after the move alone.
            let stay = STAY.replace("SideEffectUnplaced", "DerivedChanged");
            let stay = stay.replace("m.cpp", "a.cpp");
            let stays = if name == "reached" { vec![stay] } else { Vec::new() };
            assert_eq!(causes(&root, &summary), stays, "{name} {std}");
            if name == "reached" {
                let first = first_rejection(&summary);
                let rows = ["DerivedChanged", "SideEffectUnplaced"]
                    .map(|k| format!("a.cpp: finding: {k}"));
                assert_eq!(first, rows, "{name} {std}");
            }
            assert_eq!(patch.contains("return ::acme::f(1);"), name == "step", "{patch}");
            let value = || {
                let clang = exit(&root, "src", units, oracle::oracle().link(), std);
                (clang, gcc.as_ref().map(|gcc| exit(&root, "src", units, gcc.command(), std)))
            };
            let before = value();
            let mut apply = proc::tool("patch");
            apply.args(["-s", "-p0", "-d"]).arg(root.join("src"));
            let status = apply.arg("-i").arg(root.join("final.patch")).status().unwrap();
            assert!(status.success(), "{name} {std}\n{patch}");
            let seven = (7, gcc.as_ref().map(|_| 7));
            assert_eq!((before, value()), (seven, seven), "{name} {std}\n{patch}");
        }
    }
}
