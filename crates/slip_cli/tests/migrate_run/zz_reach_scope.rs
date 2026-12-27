//! Probes: which using-directives lose their route beside a route through a class.
use super::*;

const UDIR_HEAD: &str = "#pragma once
namespace llvm {
namespace detail {
class Tag { public: friend int th(const Tag &); };
int th(const Tag &);
template <class T> int gen(const T &) { return 5; }
}
";
const TH: &str = "stay llvm::detail::th(const llvm::detail::Tag &)\n";

/// A call by name in a read-only file, made from a member function and found by
/// ordinary lookup through a using-directive at namespace scope, IS held.
#[test]
fn zz_a_read_only_member_call_found_through_a_using_directive_is_held() {
    let header = format!(
        "{UDIR_HEAD}using namespace detail;
inline int other(int x) {{ return x + 1; }}
}}
"
    );
    let fixed = "#pragma once
namespace llvm { struct Fixed { int go() { return gen(detail::Tag()); } }; }
";
    let main = "#include \"u.h\"
#include \"dep/fixed.h\"
int llvm::detail::th(const Tag &) { return 1; }
int main() { return llvm::other(1) == 2 && llvm::Fixed().go() == 5 ? 0 : 1; }
";
    let files = [("u.h", &*header), ("dep/fixed.h", fixed), ("m.cpp", main)];
    for standard in SINCE_17 {
        let on = run("zz-ro-udir", &files, TH, true, standard);
        assert_eq!((on.end().stop, on.end().movers), ("base_verified", 0), "{}", on.out);
        assert_eq!(on.reached(), ["1: llvm::detail::gen < llvm::detail::Tag"], "{}", on.out);
        let off = run("zz-ro-udir", &files, TH, false, standard);
        assert_eq!((off.end().stop, off.end().movers), ("base_verified", 0), "{}", off.out);
    }
}

/// The same directive written in a block inside `llvm`, or outside `llvm`: the
/// row keeps the ordinary route, nothing is held, the calls are respelled.
#[test]
fn zz_a_block_scope_or_outside_using_directive_keeps_its_route() {
    let block = format!(
        "{UDIR_HEAD}#define GEN(x) gen(x)
class Keep {{ public: int go() {{ using namespace detail; return GEN(detail::Tag()); }} }};
inline int other(int x) {{ return x + 1; }}
}}
"
    );
    let outside = format!(
        "{UDIR_HEAD}inline int other(int x) {{ return x + 1; }}
}}
using namespace llvm::detail;
#define GEN(x) gen(x)
inline int user() {{ return GEN(llvm::detail::Tag()); }}
"
    );
    for (tag, header, call, movers) in [
        ("zz-block", &block, "llvm::Keep().go() == 5", 3),
        ("zz-outside", &outside, "user() == 5", 2),
    ] {
        let main = format!(
            "#include \"u.h\"
int llvm::detail::th(const Tag &) {{ return 1; }}
int main() {{ return llvm::other(1) == 2 && {call} ? 0 : 1; }}
"
        );
        let files = [("u.h", &**header), ("m.cpp", &*main)];
        for standard in SINCE_17 {
            let on = run(tag, &files, TH, true, standard);
            assert_eq!((on.end().stop, on.end().movers), ("refusal_free", movers), "{}", on.out);
            assert!(on.reached().is_empty(), "{}", on.out);
        }
    }
}

/// The switch-off end of the programs of the table whose tests do not assert it.
#[test]
fn zz_switch_off_moves_nothing_where_the_tests_do_not_say() {
    let inside = keep(PLUS, "return operator+(dep::P{1}, 1);");
    let template = format!(
        "{PLUS}class Keep {{
public:
  template <class T> int add(T t) {{ return t + 1; }}
  friend int hash_value(const Loc &);
}};
"
    );
    let assertion = "}
namespace dep { struct Any { template <class T> Any(const T &) {} }; }
namespace llvm {
inline int any(dep::Any) { return 3; }
#define ANY(x) any(x)
}
namespace llvm { static_assert(sizeof(ANY(Loc(1))) == sizeof(int), \"\"); }
namespace llvm {
";
    for standard in SINCE_17 {
        for (tag, program) in [
            ("zz-off-name", [&*inside, "", "llvm::Keep().go() == 2"]),
            ("zz-off-noinst", [&*template, "", "sizeof(llvm::Keep) == 1"]),
            ("zz-off-assert", [assertion, "", "llvm::any(1) == 3"]),
        ] {
            let off = run_loc(tag, program, STAY_LOC, false, standard);
            assert_eq!(off.end().movers, 0, "{tag}: {}", off.out);
        }
    }
}
