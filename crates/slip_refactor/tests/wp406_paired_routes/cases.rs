//! WP-406 (`spec/landed/migrate/WP-406.md`): an ordinary route through
//! using-directives U1 pairs reaches its found declaration on both sides, so it
//! ties nothing (no kind-35 pair, no kind-7 `ord_udir` row). A directive the plan
//! cannot pair keeps the tie: block scope, read-only text, a macro body, an
//! alias-spelled nominee, or a namespace that moves. A pair U1 declines is safe too: verify rejects what the
//! image lost.

use super::{
    Done, case_exits, converge, engine, engine_text, one, only_c_linkage_stayer, verify_target,
};
use slip_model::migrate::StayReason;

/// The operator `==` a global template's definition finds through the
/// file-scope `using namespace legacy;` (`n == static_cast<unsigned>(n)` selects
/// the built-in `==`, as `write_unsigned` in NativeFormatting.cpp does).
const OPS: &str = "namespace legacy {
struct V { int v; };
constexpr bool operator==(V a, unsigned b) { return unsigned(a.v) == b; }
constexpr int unrelated() { return 42; }
}
";

/// The engine's image is accepted, compiles, exits as the pre image does and, on
/// the verify target, verifies.
fn assert_verified(tag: &str, done: &Done, main: &str) -> String {
    let e = engine(done);
    assert!(e.accepted && e.edited && e.clang_ok, "{tag}: {:?}\n{}", e.refusals, done.summary());
    assert_eq!(e.pin_none, 0, "{tag}: {}", done.summary());
    let image = engine_text(done, main);
    let (pre, post) = case_exits(done, &[main]);
    assert!(pre.is_some() && post == pre, "{tag}: exits {pre:?} -> {post:?}\n{image}");
    if verify_target() {
        assert_eq!(e.verified, Some(true), "{tag}: verify does not accept the image:\n{image}");
    }
    image
}

/// Whatever the plan is, it is not a wrong image: an edited image that compiles is
/// one verify accepts only if it keeps the pre image's meaning (`pin_none` 0).
fn assert_sound(tag: &str, done: &Done) {
    let e = engine(done);
    assert_eq!(e.pin_none, 0, "{tag}: pin_none\n{}", done.summary());
    if e.edited && e.clang_ok && e.verified == Some(true) {
        let main = &done.fx.sources.last().unwrap().0;
        let (pre, post) = case_exits(done, &[main.as_str()]);
        assert_eq!(pre, post, "{tag}: a verified image changes the program");
    }
}

/// The global template's definition finds `legacy::operator==` through the
/// file-scope directive only. The operator moves (no S6 seed), U1 pairs the
/// directive for the stayer and the image's found set is the pre image's.
#[test]
fn wp406_global_template_under_paired_directive_lets_candidates_move() {
    let src = format!(
        "{OPS}using namespace legacy;
template <class T> static constexpr bool fits(T n) {{ return n == static_cast<unsigned>(n); }}
static_assert(fits(3ul));
int main() {{ return fits(3ul) && unrelated() == 42 ? 0 : 1; }}
"
    );
    let tag = "wp406_global_template";
    let done = converge(tag, &[("m.cpp", &src)], &one("m.cpp"), "stay legacy::unrelated");
    assert!(done.stays("legacy::unrelated()"), "{}", done.summary());
    assert!(!done.stays("legacy::operator=="), "{}", done.summary());
    assert!(!done.stays("legacy::V"), "{}", done.summary());
    let image = assert_verified(tag, &done, "m.cpp");
    assert!(image.contains("using namespace legacy; using namespace ::acme;"), "{image}");

    // Nothing stays: the directive is retargeted (or paired), still verified.
    let tag = "wp406_global_template_all_move";
    let done = converge(tag, &[("m.cpp", &src)], &one("m.cpp"), "");
    assert!(done.out.stay_set.entries.is_empty(), "{}", done.summary());
    assert_verified(tag, &done, "m.cpp");
}

#[test]
fn wp406_directive_inside_linkage_block_keeps_its_paired_route() {
    let src = format!(
        "{OPS}extern \"C++\" {{ using namespace legacy; }}
template<class T> constexpr bool fits(T n) {{ return n == static_cast<unsigned>(n); }}
int main() {{ return fits(3ul) && unrelated() == 42 ? 0 : 1; }}\n"
    );
    let tag = "wp406_linkage_directive";
    let done = converge(tag, &[("m.cpp", &src)], &one("m.cpp"), "stay legacy::unrelated");
    assert!(!done.stays("legacy::operator=="), "{}", done.summary());
    let image = assert_verified(tag, &done, "m.cpp");
    assert!(image.contains("using namespace legacy; using namespace ::acme;"), "{image}");
}

#[test]
fn wp406_macro_spelled_directive_nominee_keeps_the_tie() {
    for (tag, directive) in [
        ("wp406_macro_nominee", "#define NAME legacy\nusing namespace NAME;"),
        ("wp406_macro_nominee_argument", "#define SAME(x) x\nusing namespace SAME(legacy);"),
    ] {
        let src = format!(
            "{OPS}{directive}
template<class T> constexpr bool fits(T n) {{ return n == static_cast<unsigned>(n); }}
int main() {{ return fits(3ul) && legacy::unrelated() == 42 ? 0 : 1; }}\n"
        );
        for (mode, policy) in [("mixed", "stay legacy::unrelated"), ("all", "")] {
            let tag = format!("{tag}_{mode}");
            let done = converge(&tag, &[("m.cpp", &src)], &one("m.cpp"), policy);
            assert_eq!(
                done.reasons("legacy::operator=="),
                [StayReason::S6Pin],
                "{}",
                done.summary()
            );
            assert!(engine(&done).clang_ok, "{tag}: {}", done.summary());
            assert_sound(&tag, &done);
        }
    }

    let nested = "namespace legacy { namespace part {
struct V { int v; };
constexpr bool operator==(V a, unsigned b) { return unsigned(a.v) == b; }
} constexpr int unrelated() { return 42; } }
#define NAME legacy
using namespace NAME::part;
template<class T> constexpr bool fits(T n) { return n == static_cast<unsigned>(n); }
int main() { return fits(3ul) && legacy::unrelated() == 42 ? 0 : 1; }
";
    let tag = "wp406_macro_nominee_prefix";
    let done = converge(tag, &[("m.cpp", nested)], &one("m.cpp"), "stay legacy::unrelated");
    assert_eq!(done.reasons("legacy::part::operator=="), [StayReason::S6Pin], "{}", done.summary());
    assert!(engine(&done).clang_ok, "{}", done.summary());
    assert_sound(tag, &done);
}

/// A spelling through a namespace alias does not qualify for paired reach.
#[test]
fn wp406_alias_spelled_directive_nominee_keeps_the_tie() {
    let src = format!(
        "{OPS}namespace L = legacy;
using namespace L;
template<class T> constexpr bool fits(T n) {{ return n == static_cast<unsigned>(n); }}
int main() {{ return fits(3ul) && unrelated() == 42 ? 0 : 1; }}
"
    );
    for (tag, policy) in
        [("wp406_alias_nominee_mixed", "stay legacy::unrelated"), ("wp406_alias_nominee_all", "")]
    {
        let done = converge(tag, &[("m.cpp", &src)], &one("m.cpp"), policy);
        assert_eq!(done.reasons("legacy::operator=="), [StayReason::S6Pin], "{}", done.summary());
        let e = engine(&done);
        assert!(e.accepted && e.edited && e.clang_ok, "{}", done.summary());
        assert_eq!(e.pin_none, 0, "{}", done.summary());
        let (pre, post) = case_exits(&done, &["m.cpp"]);
        assert_eq!((pre, post), (Some(0), Some(0)), "{}", done.summary());
        let image = engine_text(&done, "m.cpp");
        assert!(image.contains("using namespace L;"), "{image}");
        assert!(!image.contains("using namespace ::acme;"), "{image}");
    }
}

#[test]
fn wp406_alias_qualified_directive_nominee_keeps_the_tie() {
    let src = "namespace legacy { namespace part {
struct V { int v; };
constexpr bool operator==(V a, unsigned b) { return unsigned(a.v) == b; }
} constexpr int unrelated() { return 42; } }
namespace L = legacy;
using namespace L::part;
template<class T> constexpr bool fits(T n) { return n == static_cast<unsigned>(n); }
int main() { return fits(3ul) && legacy::unrelated() == 42 ? 0 : 1; }
";
    let tag = "wp406_alias_nominee_prefix";
    let done = converge(tag, &[("m.cpp", src)], &one("m.cpp"), "stay legacy::unrelated");
    assert_eq!(done.reasons("legacy::part::operator=="), [StayReason::S6Pin], "{}", done.summary());
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{}", done.summary());
    assert_eq!(e.pin_none, 0, "{}", done.summary());
    assert_eq!(case_exits(&done, &["m.cpp"]), (Some(0), Some(0)), "{}", done.summary());
}

/// The `<mutex>` shape: a template in a read-only header, included after the
/// owned file's directive, finds the operator through it. Its holder never moves,
/// yet the operator moves: the paired directive serves it on the movers' side.
#[test]
fn wp406_read_only_template_after_owned_directive_lets_candidates_move() {
    let dep = "namespace other {
template <class T> constexpr bool fits(T n) { return n == static_cast<unsigned>(n); }
}
";
    let src = format!(
        "{OPS}using namespace legacy;
#include \"dep/t.h\"
static_assert(other::fits(3ul));
int main() {{ return other::fits(3ul) && unrelated() == 42 ? 0 : 1; }}
"
    );
    let tag = "wp406_read_only_template";
    let files = [("dep/t.h", dep), ("m.cpp", src.as_str())];
    let done = converge(tag, &files, &one("m.cpp"), "stay legacy::unrelated");
    assert!(!done.stays("legacy::operator=="), "{}", done.summary());
    assert!(done.out.stay_set.entries.iter().all(|e| e.reasons != [StayReason::S6Pin]));
    assert_verified(tag, &done, "m.cpp");
}

/// Control: the directive is in read-only text, which U1 cannot edit. The
/// template and the operator keep their kind-35 tie: the operator stays.
#[test]
fn wp406_read_only_directive_keeps_the_tie() {
    let dep = "using namespace legacy;
template <class T> constexpr bool fits(T n) { return n == static_cast<unsigned>(n); }
";
    let src = format!(
        "{OPS}#include \"dep/u.h\"
static_assert(fits(3ul));
int main() {{ return fits(3ul) ? 0 : 1; }}
"
    );
    let tag = "wp406_read_only_directive";
    let done = converge(tag, &[("dep/u.h", dep), ("m.cpp", src.as_str())], &one("m.cpp"), "");
    assert_eq!(done.reasons("legacy::operator=="), [StayReason::S6Pin], "{}", done.summary());
    assert!(!done.stays("legacy::unrelated()"), "{}", done.summary());
    assert_sound(tag, &done);
}

/// Attack: directives the applied plan does not pair keep the tie. A block-scope
/// directive (U1 keeps it: a pair would change the body), a macro-written one
/// or one written as a macro argument (U1 cannot write its edit), and one in a namespace that moves (the image's
/// nominee would be visible from a different enclosing namespace).
#[test]
fn wp406_unpaired_directives_keep_the_tie() {
    let block = format!(
        "{OPS}template <class T> constexpr bool fits(T n) {{
    using namespace legacy;
    return n == static_cast<unsigned>(n);
}}
static_assert(fits(3ul));
int main() {{ return fits(3ul) ? 0 : 1; }}
"
    );
    let macro_written = format!(
        "{OPS}#define USE_LEGACY using namespace legacy;
USE_LEGACY
template <class T> constexpr bool fits(T n) {{ return n == static_cast<unsigned>(n); }}
static_assert(fits(3ul));
int main() {{ return fits(3ul) ? 0 : 1; }}
"
    );
    // Written as a macro argument: its token is in the file, but U1 keeps a
    // directive whose location is a macro expansion.
    let macro_argument = format!(
        "{OPS}#define SAME(x) x
SAME(using namespace legacy;)
template <class T> constexpr bool fits(T n) {{ return n == static_cast<unsigned>(n); }}
static_assert(fits(3ul));
int main() {{ return fits(3ul) ? 0 : 1; }}
"
    );
    for (tag, src) in [
        ("wp406_block_directive", &block),
        ("wp406_macro_directive", &macro_written),
        ("wp406_macro_argument_directive", &macro_argument),
    ] {
        let done = converge(tag, &[("m.cpp", src)], &one("m.cpp"), "");
        assert_eq!(
            done.reasons("legacy::operator=="),
            [StayReason::S6Pin],
            "{tag}: {}",
            done.summary()
        );
        assert!(!done.stays("legacy::unrelated()"), "{tag}: {}", done.summary());
        assert_sound(tag, &done);
    }

    // A directive in a namespace under `--from` (it moves with its namespace or
    // is pinned there): kind 7 keeps the candidate with the staying template.
    let moving = "namespace legacy { namespace impl {
struct V { int v; };
constexpr bool operator==(V a, unsigned b) { return unsigned(a.v) == b; }
} }
namespace legacy { namespace detail {
using namespace impl;
template <class T> constexpr bool fits(T n) { return n == static_cast<unsigned>(n); }
} }
namespace legacy { constexpr int unrelated() { return 42; } }
static_assert(legacy::detail::fits(3ul));
int main() { return legacy::detail::fits(3ul) ? 0 : 1; }
";
    // A chain whose second directive is in a namespace under `--from`: one
    // unpaired directive on the path keeps the whole route held.
    let chain = "namespace legacy { namespace a {
struct V { int v; };
constexpr bool operator==(V a, unsigned b) { return unsigned(a.v) == b; }
} namespace b { using namespace a; }
constexpr int unrelated() { return 42; } }
using namespace legacy::b;
template <class T> constexpr bool fits(T n) { return n == static_cast<unsigned>(n); }
static_assert(fits(3ul));
int main() { return fits(3ul) ? 0 : 1; }
";
    let tag = "wp406_chain_with_unpaired_link";
    let done = converge(tag, &[("m.cpp", chain)], &one("m.cpp"), "");
    assert_eq!(done.reasons("legacy::a::operator=="), [StayReason::S4Adl], "{}", done.summary());
    assert_sound(tag, &done);

    let tag = "wp406_moving_namespace_directive";
    let done = converge(tag, &[("m.cpp", moving)], &one("m.cpp"), "stay legacy::detail::fits");
    assert!(done.stays("legacy::impl::operator=="), "{}", done.summary());
    assert!(!done.stays("legacy::unrelated()"), "{}", done.summary());
    assert_sound(tag, &done);
}

/// Attack: the destination already declares a same-name function. The pair
/// makes the resident `acme::operator==` visible to the template's definition
/// too, so its image found set is not the image of the pre-image one. The
/// database has every unit, so the instantiations decide (`spec/verify.md`
/// §4 step 2r): verify accepts the image where none selects the resident, and
/// rejects it where one does, which returns 1 for 0. The same two programs
/// in every mode of `migrate run`, and in the open world, where the changed
/// lookup is enough to reject:
/// `wp406_a_resident_operator_moves_where_no_instantiation_selects_it`.
#[test]
fn wp406_resident_same_name_function_is_safe() {
    let resident = "namespace acme {
struct W { int w; };
constexpr bool operator==(W a, unsigned b) { return unsigned(a.w) == b; }
}
";
    let chosen = "namespace other {
struct Z { int z; operator unsigned() const { return 3u; } };
template <class T> constexpr bool operator==(Z, T) { return true; }
}
namespace acme { constexpr bool operator==(other::Z, unsigned) { return false; } }
";
    for (tag, dep, call, value) in [
        ("wp406_resident_operator", resident, "3ul", 0),
        ("wp406_resident_operator_chosen", chosen, "other::Z()", 1),
    ] {
        let src = format!(
            "#include \"dep/r.h\"
{OPS}using namespace legacy;
template <class T> static constexpr bool fits(T n) {{ return n == static_cast<unsigned>(n); }}
static_assert(fits(3ul));
int main() {{ return fits({call}) && unrelated() == 42 ? 0 : 1; }}
"
        );
        let files = [("dep/r.h", dep), ("m.cpp", src.as_str())];
        let done = converge(tag, &files, &one("m.cpp"), "stay legacy::unrelated");
        assert!(done.stays("legacy::unrelated()"), "{}", done.summary());
        assert!(!done.stays("legacy::operator=="), "{}", done.summary());
        assert_sound(tag, &done);
        let e = engine(&done);
        let image = engine_text(&done, "m.cpp");
        assert!(image.contains("using namespace legacy; using namespace ::acme;"), "{image}");
        assert_eq!(case_exits(&done, &["m.cpp"]), (Some(0), Some(value)), "{tag}:\n{image}");
        if verify_target() {
            assert_eq!(e.verified, Some(value == 0), "{tag}:\n{image}");
        }
    }
}

/// A paired route can leave its directive's namespace with nothing staying, so
/// U1 retargets the directive, and a C-linkage redefinition after it is asked
/// again. A rooted respelling (`int ::legacy::c_var = 1;`) compiles but drops
/// the global binding `::c_var` (`[dcl.link]`): a different program. The
/// retarget leaves the declarator no split projection and no certified
/// in-place path; the plan's projection with its certified retarget gives
/// the keep-as-written verdict (WP-5408), so the definition keeps its
/// spelling with no edit and the program is kept (WP-252).
/// `legacy::c_var` stays (the dependency declares it), and verify rejects every
/// run that keeps a C-linkage entity (`spec/verify.md` §2.3), so the verify
/// target asserts that rejection and no other.
#[test]
fn wp406_c_linkage_redefinition_after_a_retargeted_directive_is_safe() {
    let main = r#"#include "dep/dep.h"
namespace legacy {
struct M {
  unsigned long long v;
};
extern "C" { extern int c_var; }
namespace literals {
constexpr M operator""_m(unsigned long long v) { return {v}; }
}
}
using namespace legacy::literals;
static_assert((5_m).v == 5);
inline int k() { return legacy::c_var; }
extern "C" { int c_var = 1; }
int main() { return k() - 1; }
"#;
    let dep = "#pragma once\nnamespace legacy {\nextern \"C\" { extern int c_var; }\n}\n";
    let tag = "wp406_c_linkage_after_retarget";
    let done = converge(tag, &[("a.cpp", main), ("dep/dep.h", dep)], &one("a.cpp"), "");
    let literal = "legacy::literals::operator\"\"_m(unsigned long long)";
    assert!(!done.stays(literal) && !done.stays("legacy::M"), "{tag}: {}", done.summary());
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{tag}: {:?}\n{}", e.refusals, done.summary());
    assert_eq!(e.pin_none, 0, "{tag}: {}", done.summary());
    let image = engine_text(&done, "a.cpp");
    assert!(image.contains("using namespace acme::literals;"), "{tag}:\n{image}");
    let (pre, post) = case_exits(&done, &["a.cpp"]);
    assert!(pre.is_some() && post == pre, "{tag}: exits {pre:?} -> {post:?}\n{image}");
    assert!(image.contains("\nextern \"C\" { int c_var = 1; }\n"), "{tag}:\n{image}");
    assert!(!image.contains("::c_var = 1"), "{tag}:\n{image}");
    if verify_target() {
        only_c_linkage_stayer(&done, "legacy::c_var")
            .unwrap_or_else(|why| panic!("{tag}: {why}\n{image}"));
    }
}

/// The routes the paired-route rule judged alive in the fixture's survey
/// (`m4.survey.paired_routes`).
fn paired_routes(done: &Done) -> u64 {
    done.fx.extracted.iter().map(|obs| obs.paired_routes).sum()
}

/// The `KnownBitsTest` shape: a dependent call in a template whose definition
/// context precedes the file's `using namespace legacy;`. Ordinary lookup runs at
/// the definition only, so Kiln records no route through the directive: the call
/// reaches the operator by argument-dependent lookup alone and its row stays tied:
/// with `V` held, the operator stays with it (moved, nothing would find it), and no
/// route counts as alive.
#[test]
fn wp406_directive_after_the_template_definition_keeps_the_tie() {
    let p = "namespace pr {
struct Out { int n = 0; };
template <class T> int show(Out &o, const T &v) { return o << v; }
}
";
    let m = "#include \"p.h\"
namespace legacy {
struct V {};
inline int operator<<(pr::Out &, const V &) { return 7; }
inline int unrelated() { return 42; }
}
using namespace legacy;
int main() { pr::Out o; return pr::show(o, V{}) == 7 && unrelated() == 42 ? 0 : 1; }
";
    let tag = "wp406_directive_after_definition";
    let done = converge(tag, &[("p.h", p), ("m.cpp", m)], &one("m.cpp"), "stay legacy::V");
    assert!(done.stays("legacy::operator<<"), "{}", done.summary());
    assert!(!done.stays("legacy::unrelated()"), "{}", done.summary());
    assert_eq!(paired_routes(&done), 0, "{}", done.summary());
    assert_verified(tag, &done, "m.cpp");
}

/// Control: the directive precedes the template, so it is in effect where the
/// dependent call's ordinary lookup runs. Kiln records the route; it is alive on
/// both sides, the operator is no S6 seed, and everything moves.
#[test]
fn wp406_directive_before_the_template_definition_is_alive() {
    let p = "namespace legacy {
struct V {};
inline int operator<<(int &, const V &) { return 7; }
}
using namespace legacy;
namespace pr {
template <class T> int show(int &o, const T &v) { return o << v; }
}
";
    let m = "#include \"p.h\"
int main() { int o = 0; return pr::show(o, V{}) == 7 ? 0 : 1; }
";
    let tag = "wp406_directive_before_definition";
    let done = converge(tag, &[("p.h", p), ("m.cpp", m)], &one("m.cpp"), "");
    assert!(!done.stays("legacy::operator<<"), "{}", done.summary());
    assert!(!done.stays("legacy::V"), "{}", done.summary());
    assert!(paired_routes(&done) > 0, "{}", done.summary());
    assert_verified(tag, &done, "m.cpp");
}

/// One observer's early directive serves the winning operator in a shared
/// template. Another observer includes the template before its own directive
/// and relies on ADL alone there. Keep the mixed hold on the first replay so
/// its proof does not permit removing an ADL candidate from the second.
#[test]
fn wp406_shared_operator_replay_keeps_the_mixed_hold() {
    let lib = "#pragma once
namespace legacy {
struct Raw {};
template<class S, class T>
auto operator<<(S &&, const T &) -> typename T::result { return 7; }
inline int unrelated() { return 42; }
}
namespace printer {
struct Printable { using result = int; };
}
namespace fallback {
struct Value {};
inline int operator<<(legacy::Raw &, const Value &) { return 3; }
}
";
    let printer = "#pragma once
namespace printer {
template<class T> int print(legacy::Raw &out, const T &value) {
  return out << value;
}
}
";
    let a = "#include \"lib.h\"
namespace { using namespace legacy; }
#include \"printer.h\"
int main() {
  legacy::Raw out;
  return printer::print(out, printer::Printable{}) == 7 ? 0 : 1;
}
";
    let b = "#include \"lib.h\"
#include \"printer.h\"
using namespace legacy;
int main() {
  legacy::Raw out;
  return printer::print(out, fallback::Value{}) == 3 && unrelated() == 42 ? 0 : 1;
}
";
    let tag = "wp406_shared_operator_replay";
    let done = converge(
        tag,
        &[("lib.h", lib), ("printer.h", printer), ("a.cpp", a), ("b.cpp", b)],
        &[("a.cpp", &[]), ("b.cpp", &[])],
        "stay legacy::Raw",
    );
    assert!(done.stays("legacy::operator<<"), "{}", done.summary());
    assert!(!done.stays("legacy::unrelated()"), "{}", done.summary());
    assert_verified(tag, &done, "a.cpp");
    assert_verified(tag, &done, "b.cpp");
}
