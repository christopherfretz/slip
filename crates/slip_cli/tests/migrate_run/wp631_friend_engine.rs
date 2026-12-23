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
                    assert_eq!(get_str(&summary, "stop_reason"), Some("rejected"), "{}", p.name);
                    assert_eq!(kinds(&summary), ["SideEffectUnplaced"], "{} {std}", p.name);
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

/// The kind of every finding for which the engine holds a reader.
fn kinds(summary: &Value) -> Vec<String> {
    let control = rounds_of(summary)
        .last()
        .and_then(|r| get_field(r, "site_ladders"))
        .and_then(|s| get_field(s, "judged_control"))
        .unwrap();
    let readers = get_field(control, "unpublished").and_then(|u| get_field(u, "readers"));
    readers
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .flat_map(|reader| get_field(reader, "rows").and_then(Value::as_array).unwrap())
        .map(|row| get_str(get_field(row, "evidence").unwrap(), "kind").unwrap().to_owned())
        .collect()
}
