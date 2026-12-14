//! WP-306: route decisions reduced from LLVM lib/Support, with the engine's
//! edited image checked by Clang 19 and by `slip verify` in the verify target.

use super::*;

fn verified_image(tag: &str, source: &str) -> String {
    engine_text(&verified_run(tag, &[("m.cpp", source)]), "m.cpp")
}

fn verified_run(tag: &str, files: &[(&str, &str)]) -> Done {
    let done = rq_case(tag, files, &["m.cpp"]);
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{tag}: {:?}\n{}", e.refusals, done.summary());
    if verify_target() {
        assert_eq!(e.verified, Some(true), "{tag}: {}", done.summary());
    }
    assert_eq!(rq_same_exit(tag, &done, &["m.cpp"]), Some(0));
    done
}

const INDIRECT_OPERATOR_DECLARATIONS: &str = r"
namespace legacy {
namespace detail {
struct Number { int n; };
inline Number &operator+=(Number &a, int b) { a.n -= b; return a; }
Number &operator+=(Number &, long);
}
}
";

const INDIRECT_OPERATOR_BODY: &str = r"
Number &detail::operator+=(Number &a, long b) {
    a.n += int(b);
    return a;
}
int main() {
    Number a{1};
    int add = (a += 3L).n;
    return add == 4 && (a += 1).n == 3 ? 0 : 1;
}
";

const LOOKUP_DIRECTIVES: &str = "using namespace legacy;\nusing namespace detail;\n";

#[test]
fn wp306_overloaded_operator_declarator_follows_selected_route_through_directives() {
    // SlowDynamicAPInt.cpp's namespace-qualified overload is visible through
    // a directive. Both overloads have definitions, with different results.
    // Keep the lookup directives in the read-only dependency.
    let dependency = format!(
        "namespace legacy::detail {{ inline int fixed() {{ return 0; }} }}\n{LOOKUP_DIRECTIVES}"
    );
    let source = format!(
        "#include \"dep/lookup.h\"\n{INDIRECT_OPERATOR_DECLARATIONS}{INDIRECT_OPERATOR_BODY}"
    );
    let tag = "wp306_overloaded_operator";
    let done = verified_run(tag, &[("m.cpp", &source), ("dep/lookup.h", &dependency)]);
    let image = engine_text(&done, "m.cpp");
    assert!(image.contains("::acme::detail::operator+="), "{image}");
    // The wrong image still builds, but the call selects the int overload.
    // It must produce a real mismatch, rather than a parse or harness refusal.
    let needle = "a += 3L";
    assert_eq!(image.matches(needle).count(), 1, "{image}");
    let root = done.fx.tree.root();
    let pre = root.join("zz_epre");
    let wrong = root.join("wrong-overload");
    std::fs::create_dir(&wrong).unwrap();
    std::fs::create_dir(wrong.join("dep")).unwrap();
    std::fs::write(wrong.join("dep/lookup.h"), dependency).unwrap();
    std::fs::write(wrong.join("m.cpp"), image.replace(needle, "a += 3")).unwrap();
    let observers = one("m.cpp");
    assert_eq!(clang_image_exit(&wrong, &root.join("wrong-objects"), &observers), Some(1));
    if verify_target() {
        let kept = stayer_unit_ids(&done.out.stay_set, root, &pre);
        let image = verify_cli::Image {
            pre: &pre,
            post: &wrong,
            observers: &observers,
            declared: "relocate legacy => :: acme\n",
            kept_keys: &kept,
            stays: &[],
            std: "c++20",
        };
        let outcome = verify_cli::verify_image(&root.join("wrong-verify"), &image);
        let verify_cli::Outcome::Rejected(rejection) = outcome else {
            panic!("{outcome:?}");
        };
        assert_eq!(
            rejection.lines,
            ["finding changed 1 main()", "observers mismatch=1", "verdict not_verified"],
            "{rejection:?}"
        );
    }
}

/// With both directives owned and a policy retaining the old view, the engine
/// reroots the operator. WP-351 (the `SlowDynamicAPInt.cpp` shape): `detail` is
/// found through `using namespace legacy;`, so its directive is written from the
/// global namespace and paired, and the first is paired behind its guard; verify
/// accepts every nomination (before, it rejected both as dropped).
#[test]
fn wp306_owned_directives_with_old_view_are_paired() {
    let source = format!(
        "namespace legacy::detail {{ int stays(); }}\n{INDIRECT_OPERATOR_DECLARATIONS}\
         {LOOKUP_DIRECTIVES}{INDIRECT_OPERATOR_BODY}"
    );
    let tag = "wp306_owned_directives";
    let done =
        converge(tag, &[("m.cpp", &source)], &one("m.cpp"), "stay legacy::detail::stays()\n");
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{}", done.summary());
    let image = engine_text(&done, "m.cpp");
    assert!(image.contains("::acme::detail::operator+="), "{image}");
    assert!(
        image.contains(
            "using namespace legacy; namespace acme { } using namespace ::acme;\n\
             using namespace ::legacy::detail; using namespace ::acme::detail;\n"
        ),
        "{image}"
    );
    assert_eq!(rq_same_exit(tag, &done, &["m.cpp"]), Some(0));
    if verify_target() {
        let outcome = e.shared.as_ref().and_then(|s| s.outcome.as_ref());
        assert!(matches!(outcome, Some((verify_cli::Outcome::Verified, _))), "{outcome:?}");
    }
}

/// Optional.cpp's explicitly qualified operator declarator reroots.
#[test]
fn wp306_explicit_operator_declarator_id_reroots() {
    let source = r"
namespace legacy {
struct Stream { int n; };
struct Optional { int n; };
Stream &operator<<(Stream &, Optional);
}
legacy::Stream &legacy::operator<<(legacy::Stream &s, legacy::Optional o) {
    s.n += o.n;
    return s;
}
int main() {
    legacy::Stream s{2};
    return (s << legacy::Optional{4}).n - 6;
}
";
    let image = verified_image("wp306_optional_operator", source);
    assert!(
        image.contains("acme::Stream &acme::operator<<(acme::Stream &s, acme::Optional o)"),
        "{image}"
    );
}

/// The complete route does not by itself allow the writer to drop trivia
/// inside the multi-token anchor.
#[test]
fn wp306_namespace_operator_anchor_with_trivia_refuses() {
    let source = r"
namespace legacy { struct S {}; int operator<<(S, int); }
int legacy::operator /*anchor comment*/ <<(S, int i) { return i; }
int main() { return (legacy::S{} << 2) - 2; }
";
    let name = "legacy::operator /*anchor comment*/ <<";
    let lo = source.find(name).unwrap();
    let done = rq_case("wp306_operator_anchor_trivia", &[("m.cpp", source)], &["m.cpp"]);
    let e = engine(&done);
    assert!(!e.accepted && !e.edited, "{}", done.summary());
    assert_eq!(e.refusals, [format!("spell_rejected m.cpp+{lo}..{}", lo + name.len())]);
    assert_eq!(e.refusal_codes, ["operator_range_mismatch"], "WP-404 code");
    let root = done.fx.tree.root();
    assert_eq!(
        clang_image_exit(&root.join("zz_epre"), &root.join("pre-objects"), &one("m.cpp")),
        Some(0)
    );
}

/// The in-place query bypasses the guarded read-only reopening for the
/// two declarators. The ordinary uses still lack a namespace-view proof.
#[test]
fn wp306_conditional_reopening_refuses_the_shared_view_path() {
    let source = r#"
#include "dep/lookup.h"
namespace legacy::detail {
struct Number { int n; };
Number &operator+=(Number &, long);
int hash_value(Number);
}
Number &detail::operator+=(Number &a, long b) { a.n += int(b); return a; }
int detail::hash_value(Number a) { return a.n; }
int main() { Number a{1}; return detail::hash_value(a += 3L) - 4; }
"#;
    let plain = format!(
        "namespace legacy::detail {{ inline int fixed() {{ return 0; }} }}\n{LOOKUP_DIRECTIVES}"
    );
    let control =
        verified_run("wp306_plain_reopening", &[("m.cpp", source), ("dep/lookup.h", &plain)]);
    let image = engine_text(&control, "m.cpp");
    for name in ["operator+=", "hash_value"] {
        assert!(image.contains(&format!("::acme::detail::{name}")), "{image}");
    }

    let guarded = format!(
        "namespace legacy::detail {{\n#if 1\ninline int fixed() {{ return 0; }}\n#endif\n}}\n{LOOKUP_DIRECTIVES}"
    );
    let done = rq_case(
        "wp306_conditional_reopening",
        &[("m.cpp", source), ("dep/lookup.h", &guarded)],
        &["m.cpp"],
    );
    let e = engine(&done);
    assert!(!e.accepted && !e.edited, "{}", done.summary());
    // The return type, local type and hash_value use still refuse.
    assert_eq!(
        e.refusals,
        [
            "spell_rejected m.cpp+140..146",
            "spell_rejected m.cpp+277..283",
            "spell_rejected m.cpp+297..315",
        ]
    );
    assert_eq!(e.refusal_codes, ["admit_image_lookup_failed"; 3], "WP-404 codes");
    let root = done.fx.tree.root();
    assert_eq!(
        clang_image_exit(&root.join("zz_epre"), &root.join("pre-objects"), &one("m.cpp")),
        Some(0)
    );
}

#[test]
fn wp317_guarded_reopening_allows_only_the_moving_declarators() {
    let source = r#"
#include "dep/lookup.h"
struct Number { int n; };
namespace legacy::detail {
Number &operator+=(Number &, long);
int hash_value(Number);
}
Number &detail::operator+=(Number &a, long b) { a.n += int(b); return a; }
int detail::hash_value(Number a) { return a.n; }
int main() { return legacy::detail::fixed(); }
"#;
    let guarded = format!(
        "namespace legacy::detail {{\n#if 1\ninline int fixed() {{ return 0; }}\n#endif\n}}\n{LOOKUP_DIRECTIVES}"
    );
    let done =
        verified_run("wp317_guarded_reopening", &[("m.cpp", source), ("dep/lookup.h", &guarded)]);
    let image = engine_text(&done, "m.cpp");
    assert!(image.contains("Number &::acme::detail::operator+="), "{image}");
    assert!(image.contains("int ::acme::detail::hash_value"), "{image}");
    assert!(image.contains("return legacy::detail::fixed();"), "{image}");
}

/// WP-4645 review P15: a correct declarator edit can still change ADL in
/// a retained reopening. The second case puts the call in a template.
/// Since Kiln WP-4653 the in-place query sees that use site and refuses
/// the respelling. Since Kiln WP-4780 it also checks the uses in the
/// selected opening and out-of-line bodies against retained declarations
/// and `using` directives, and that check refuses both cases first, as
/// `QualifierUnstable` (`HiddenEntity` in `p15` and `DependentName` in the
/// template before). The
/// hand-written image that makes the edit anyway still prints `-1` for
/// `7`, and `slip verify` still rejects it.
#[test]
fn wp317_declarator_admission_refuses_use_site_adl() {
    use slip_kiln::kiln::ast::NsCounterfactual;
    use slip_kiln::kiln::ast::written_refs::RefRole;
    use slip_kiln::kiln::requal::{RequalReason, RequalSession, respell_out_of_line_in_place};

    const HEADER: &str = "namespace legacy::detail { struct Number { int n; }; }
using namespace legacy;
using namespace detail;
";
    const PRE: &str = r#"#include "lookup.h"
#include <cstdio>
namespace legacy::detail { int hash_value(Number); }
int detail::hash_value(Number a) { return a.n; }
namespace legacy { int hash_value(...) { return -1; } }
namespace legacy::detail { inline int use() { Number x{7}; return hash_value(x); } }
int main() { std::printf("%d\n", legacy::detail::use()); }
"#;
    let owner = "namespace legacy::detail { int hash_value(Number); }";
    let declaration = "int detail::hash_value(Number a)";
    assert_eq!(PRE.matches(owner).count(), 1);
    assert_eq!(PRE.matches(declaration).count(), 1);
    let post = |s: &str| {
        s.replace(owner, "namespace acme::detail { int hash_value(Number); }")
            .replace(declaration, "int ::acme::detail::hash_value(Number a)")
    };
    let dependent = PRE
        .replace(
            "inline int use() { Number x{7}; return hash_value(x); }",
            "template<class T> int use(T x) { return hash_value(x); }",
        )
        .replace("legacy::detail::use()", "legacy::detail::use(legacy::detail::Number{7})");
    let scratch =
        case_scratch::Scratch::from_root(common::work_root, "wp317-use-site-adl").unwrap();
    for (tag, source) in [("p15", PRE), ("dependent", dependent.as_str())] {
        let post_source = post(source);
        let tree = |name: &str, src: &str| {
            Tree::new(
                &scratch,
                name,
                &[("m.cpp", src.as_bytes()), ("dep/lookup.h", HEADER.as_bytes())],
            )
            .unwrap()
        };
        let pre = tree(&format!("{tag}-pre"), source);
        let post = tree(&format!("{tag}-post"), &post_source);
        let observer = pre.observer("m.cpp", "c++20", &[]);
        let mut options = ParseOptions::default();
        options.written = true;
        options.pp_record = true;
        let (shard, checked) = pre
            .parse(&observer, &options, |unit| {
                assert_eq!(unit.errors(), 0);
                let ast = unit.ast();
                let selected = ast
                    .namespace_defs()
                    .find(|opening| {
                        unit.sm().offset_of(opening.namespace_kw)
                            == Some((unit.main_file().unwrap(), source.find(owner).unwrap() as u32))
                    })
                    .unwrap();
                let name_offset =
                    source.find(declaration).unwrap() + declaration.find("hash_value").unwrap();
                let (terminal, _) = ast
                    .written_refs
                    .iter()
                    .find(|(_, row)| {
                        row.role == RefRole::Redecl
                            && unit.sm().offset_of(row.range.lo)
                                == Some((unit.main_file().unwrap(), name_offset as u32))
                    })
                    .unwrap();
                let session = RequalSession::new(
                    ast,
                    unit.sm(),
                    unit.pp_record().unwrap(),
                    &NsCounterfactual::NONE,
                );
                let root = ast.symbols().intern("acme");
                // Kiln WP-4653: the in-place query checks the use sites of
                // the retained reopening. `hash_value(x)` would find
                // `legacy::hash_value(...)` once the declarator names
                // `::acme::detail`, so Kiln refused the respelling: by ADL
                // in `p15` and as a dependent unqualified call in the
                // template. Since Kiln WP-4780 the check of the selected
                // opening's own uses refuses both first.
                assert_eq!(
                    respell_out_of_line_in_place(&session, terminal, &[selected.decl], root),
                    Err(RequalReason::QualifierUnstable),
                    "{tag}"
                );
            })
            .unwrap();
        assert_eq!(shard.outcome.status, slip_model::Status::Ok);
        assert_eq!(checked, Some(()));

        let observers = one("m.cpp");
        let cc = oracle::oracle();
        for (image, expected) in [(&pre, b"7\n".as_slice()), (&post, b"-1\n".as_slice())] {
            let dir = image.root();
            let objs = ensure_objects(cc, dir, dir, &owned_observers(&observers), &[0]).unwrap();
            let exe = dir.join("app");
            let link = cc.link().args(objs).arg("-o").arg(&exe).output().unwrap();
            assert!(link.status.success(), "{:?}", String::from_utf8_lossy(&link.stderr));
            let output = proc::built(&exe).output().unwrap();
            assert!(output.status.success());
            assert_eq!(output.stdout, expected, "{tag}");
        }

        if verify_target() {
            let img = verify_cli::Image {
                pre: pre.root(),
                post: post.root(),
                observers: &observers,
                declared: "relocate legacy => :: acme\n",
                kept_keys: &[],
                stays: &["legacy::detail::use", "legacy::hash_value"],
                std: "c++20",
            };
            let outcome = verify_cli::verify_image(&scratch.join(format!("{tag}-verify")), &img);
            let verify_cli::Outcome::Rejected(rejection) = outcome else {
                panic!("{tag}: {outcome:?}");
            };
            let finding = if tag == "p15" {
                "finding changed 1 legacy::detail::use()"
            } else {
                WP317_CHANGED_USE_TEMPLATE
            };
            assert!(rejection.lines.iter().any(|line| line == finding), "{tag}: {rejection:?}");
        }
    }
}

const WP317_CHANGED_USE_TEMPLATE: &str =
    "finding changed 1 template <class> int legacy::detail::use(type-parameter-0-0)";
const WP317_GUARDED_DEPENDENCY: &str = r"
namespace legacy::detail {
struct Number { int n; };
#if 1
inline int fixed() { return 0; }
#endif
}
using namespace legacy;
using namespace detail;
";
const WP317_RETAINED_ADL: &str = r#"#include "dep/lookup.h"
namespace legacy::detail { int hash_value(Number); }
int detail::hash_value(Number a) { return a.n; }
namespace legacy { int hash_value(...) { return -1; } }
namespace legacy::detail { template<class T> int use(T x) { return hash_value(x); } }
int main() { return legacy::detail::use(legacy::detail::Number{7}) == 7 ? 0 : 1; }
"#;

const WP317_ADL_AT_INSTANTIATION: &str = r#"#include "dep/lookup.h"
namespace legacy { int hash_value(...) { return -1; } }
namespace legacy::detail { template<class T> int use(T x) { return hash_value(x); } }
namespace legacy::detail { int hash_value(Number); }
int detail::hash_value(Number a) { return a.n; }
int main() { return legacy::detail::use(legacy::detail::Number{7}) == 7 ? 0 : 1; }
"#;

fn wp317_assert_dependent_declarator_kept(tag: &str, source: &str, reasons: &[StayReason]) {
    let done = converge(
        tag,
        &[("m.cpp", source), ("dep/lookup.h", WP317_GUARDED_DEPENDENCY)],
        &one("m.cpp"),
        "stay legacy::detail::use\nstay legacy::hash_value\n",
    );
    assert_eq!(done.reasons("legacy::detail::hash_value(legacy::detail::Number)"), reasons);
    let e = engine(&done);
    assert!(!e.accepted && !e.edited, "{}", done.summary());
    assert_eq!(e.refusals, ["no_edit +0..0"]);
    let root = done.fx.tree.root();
    assert_eq!(
        clang_image_exit(&root.join("zz_epre"), &root.join("pre-objects"), &one("m.cpp")),
        Some(0)
    );
}

/// P15 through the engine after WP-316. Definition-time ordinary lookup
/// ties the selected overload to the retained template before spelling.
#[test]
fn wp317_p15_guarded_dependent_reopening_keeps_definition_time_overload() {
    let source = WP317_RETAINED_ADL
        .replace("#include \"dep/lookup.h\"\n", "#include \"dep/lookup.h\"\n#include <cstdio>\n");
    wp317_assert_dependent_declarator_kept(
        "wp317_p15_guarded_dependent",
        &source,
        // WP-346: the staying dependency class `Number` brings it too (kind 7 `h_op`).
        &[StayReason::S4Adl, StayReason::S6Pin],
    );
}

#[test]
fn wp317_guarded_declarator_with_only_a_dependent_adl_use_stays() {
    wp317_assert_dependent_declarator_kept(
        "wp317_guarded_adl_only",
        WP317_RETAINED_ADL,
        &[StayReason::S4Adl, StayReason::S6Pin],
    );
}

/// Declaring the overload after the template leaves it outside ordinary
/// lookup at definition. Instantiation's ADL still keeps it.
#[test]
fn wp317_instantiation_adl_keeps_the_later_declarator() {
    wp317_assert_dependent_declarator_kept(
        "wp317_instantiation_adl",
        WP317_ADL_AT_INSTANTIATION,
        &[StayReason::S4Adl],
    );
}

fn wp317_assert_wrapped_declarator_refused(tag: &str, source: &str, stay: &str) {
    let done = converge(
        tag,
        &[("m.cpp", source), ("dep/lookup.h", WP317_GUARDED_DEPENDENCY)],
        &one("m.cpp"),
        stay,
    );
    let e = engine(&done);
    assert!(!e.accepted && !e.edited, "{}", done.summary());
    let name = "detail::hash_value";
    let lo = source.find(name).unwrap();
    assert_eq!(
        e.refusals,
        [format!("declarator_placement_unknown m.cpp+{lo}..{}", lo + name.len())],
        "{}",
        done.summary()
    );
    let root = done.fx.tree.root();
    assert_eq!(
        clang_image_exit(&root.join("zz_epre"), &root.join("pre-objects"), &one("m.cpp")),
        Some(0)
    );
}

#[test]
fn wp317_wrapped_root_refuses_in_place_declarator() {
    let source = r#"#include "dep/lookup.h"
namespace legacy { namespace detail { int hash_value(int); } inline int keep() { return 0; } }
int detail::hash_value(int a) { return a + legacy::keep(); }
int main() { return legacy::detail::hash_value(0); }
"#;
    wp317_assert_wrapped_declarator_refused(
        "wp317_wrapped_root_declarator",
        source,
        "stay legacy::keep\n",
    );
}

#[test]
fn wp317_wrapped_owner_reopening_refuses_in_place_declarator() {
    let source = r#"#include "dep/lookup.h"
namespace legacy::detail { int hash_value(int); }
namespace legacy { namespace detail { inline int keep() { return 0; } } inline int other() { return 0; } }
int detail::hash_value(int a) { return a + legacy::detail::keep(); }
int main() { return legacy::detail::hash_value(0) + legacy::other(); }
"#;
    wp317_assert_wrapped_declarator_refused(
        "wp317_wrapped_owner_opening_declarator",
        source,
        "stay legacy::detail::keep\n",
    );
}

/// Inside the enclosing namespace, the operator redeclaration keeps its
/// qualified text while the root opening and the caller's type move.
#[test]
fn wp306_qualified_operator_in_moving_root_keeps_its_spelling() {
    let source = r"
namespace legacy {
namespace detail {
struct Number { int n; };
Number &operator+=(Number &, int);
inline Number &operator+=(Number &a, long b) { a.n -= int(b); return a; }
}
detail::Number &detail::operator+=(detail::Number &a, int b) {
    a.n += b;
    return a;
}
}
int main() {
    legacy::detail::Number a{4};
    int add = (a += 2).n;
    return add == 6 && (a += 1L).n == 5 ? 0 : 1;
}
";
    let image = verified_image("wp306_qualified_operator_keep", source);
    assert!(image.contains("detail::Number &detail::operator+="), "{image}");
    assert!(image.contains("acme::detail::Number a{4};"), "{image}");
}

/// A class anchor carries the root edit. The member's exact operator spelling
/// is its tail, including trivia that the namespace-operator writer refuses.
#[test]
fn wp306_member_operator_tail_preserves_its_spelling() {
    let source = r"
namespace legacy {
struct Counter { int n; Counter &operator+=(int); };
}
legacy::Counter &legacy::Counter::operator /*member tail*/ +=(int step) {
    n += step;
    return *this;
}
int main() {
    legacy::Counter c{2};
    return (c += 3).n - 5;
}
";
    let image = verified_image("wp306_member_operator_tail", source);
    assert!(image.contains("acme::Counter::operator /*member tail*/ +="), "{image}");
}

#[test]
fn wp306_conversion_declarator_keeps_its_target_type() {
    let source = r"
namespace legacy {
struct Target { int n; };
struct Handle { operator Target() const; };
}
legacy::Handle::operator legacy::Target() const { return {5}; }
int main() { return static_cast<legacy::Target>(legacy::Handle{}).n - 5; }
";
    let image = verified_image("wp306_conversion_declarator", source);
    assert!(image.contains("acme::Handle::operator acme::Target() const"), "{image}");
}

#[test]
fn wp306_cache_pruning_block_directive_uses_its_function_context() {
    let source = r"
namespace clock_api {
using seconds = long;
inline namespace clocks {
struct system_clock { static constexpr int now() { return 1; } };
}
}
namespace legacy { int prune(); }
int legacy::prune() {
    using namespace clock_api;
    return seconds(2) + system_clock::now();
}
int main() { return legacy::prune() - 3; }
";
    let image = verified_image("wp306_cache_pruning", source);
    assert!(image.contains("int acme::prune()"), "{image}");
    assert!(image.contains("return seconds(2) + system_clock::now();"), "{image}");
}

#[test]
fn wp306_tar_writer_block_directive_retains_ordinary_and_adl_routes() {
    let source = r"
namespace legacy {
struct StringRef { int n; };
namespace sys::fs {
enum CreationDisposition { CD_CreateAlways = 2 };
enum OpenFlags { OF_None = 3 };
inline int openFileForWrite(StringRef s, CreationDisposition d, OpenFlags f) {
    return s.n + int(d) + int(f);
}
}
struct TarWriter { static int create(StringRef); };
}
int legacy::TarWriter::create(StringRef s) {
    using namespace sys::fs;
    return openFileForWrite(s, CD_CreateAlways, OF_None);
}
int main() { return legacy::TarWriter::create({4}) - 9; }
";
    let image = verified_image("wp306_tar_writer", source);
    assert!(image.contains("int acme::TarWriter::create(StringRef s)"), "{image}");
    assert!(image.contains("using namespace sys::fs;"), "{image}");
    assert!(image.contains("return openFileForWrite(s, CD_CreateAlways, OF_None);"), "{image}");
}

#[test]
fn wp306_resolved_type_qualifier_keeps_the_member_spelling() {
    let source = r"
namespace legacy {
template<bool B> struct Flag { static constexpr bool value = B; };
constexpr Flag<true> get(int *) { return {}; }
}
int main() { return !decltype(legacy::get((int *)nullptr))::value; }
";
    let image = verified_image("wp306_type_qualifier", source);
    assert!(image.contains("!decltype(acme::get((int *)nullptr))::value"), "{image}");
}

#[test]
fn wp306_dependent_type_qualifier_keeps_the_member_spelling() {
    let source = r"
namespace legacy {
template<bool B> struct Flag { static constexpr bool value = B; };
template<class T> struct CopyAssignable {
    template<class U>
    static auto test(U*) -> decltype(*static_cast<U*>(nullptr) = *static_cast<const U*>(nullptr), Flag<true>{}) {
        return {};
    }
    static Flag<false> test(...) { return {}; }
    static constexpr bool value = decltype(test((T*)nullptr))::value;
};
}
int main() { return !legacy::CopyAssignable<int>::value; }
";
    let image = verified_image("wp306_dependent_type_qualifier", source);
    assert!(image.contains("= decltype(test((T*)nullptr))::value;"), "{image}");
    assert!(image.contains("!acme::CopyAssignable<int>::value"), "{image}");
}

/// WP-218 probe: ask Kiln the precise in-place split question next to the
/// whole-opening `admit_moved` refusal.
#[test]
fn wp218_lookup_over_a_guarded_reopening() {
    use slip_kiln::kiln::ast::written_refs::RefRole;
    use slip_kiln::kiln::requal::{RequalSession, respell_admissible_projected};

    const HEADER: &str = "namespace legacy::detail {\n#if 1\ninline int fixed() { return 0; }\n#endif\n}\nusing namespace legacy;\nusing namespace detail;\n";
    const SOURCE: &str = "#include \"dep/lookup.h\"\nnamespace legacy::detail {\nstruct S {};\nint f(S) { return 1; }\n}\nint main() { return detail::f(S{}) - 1; }\n";
    let scratch = case_scratch::Scratch::from_root(common::work_root, "wp218-guarded").unwrap();
    let macro_source = SOURCE
        .replace("int main()", "#define IDENT(x) x\nint main()")
        .replace("detail::f(S{})", "IDENT(detail::f(S{}))");
    for (tag, source) in [("file", SOURCE), ("argument", macro_source.as_str())] {
        let tree = Tree::new(
            &scratch,
            tag,
            &[("m.cpp", source.as_bytes()), ("dep/lookup.h", HEADER.as_bytes())],
        )
        .unwrap();
        let observer = tree.observer("m.cpp", "c++17", &[]);
        let mut options = ParseOptions::default();
        options.written = true;
        options.pp_record = true;
        let (shard, checked) = tree
            .parse(&observer, &options, |unit| {
                assert_eq!(unit.errors(), 0);
                let ast = unit.ast();
                let file = unit.main_file().unwrap();
                let name = ast.symbols().intern("legacy");
                let moving = ast
                    .namespace_defs()
                    .find(|opening| {
                        ast.decls.get(opening.decl).name().as_ident() == Some(name)
                            && unit
                                .sm()
                                .offset_of(opening.namespace_kw)
                                .is_some_and(|(fid, _)| fid == file)
                    })
                    .unwrap();
                let session = RequalSession::with_retained_openings(
                    ast,
                    unit.sm(),
                    unit.pp_record().unwrap(),
                    &[moving.decl],
                    ast.symbols().intern("acme"),
                    &[],
                )
                .unwrap();
                let start = source.find("detail::f(S{})").unwrap() as u32;
                for (offset, role, prefix) in [(8, RefRole::Expr, 1), (10, RefRole::Type, 0)] {
                    let (row, _) = ast
                        .written_refs
                        .iter()
                        .find(|(_, row)| {
                            row.role == role
                                && unit.sm().offset_of(unit.sm().spelling_loc(row.range.lo))
                                    == Some((file, start + offset))
                        })
                        .unwrap();
                    let answer = respell_admissible_projected(&session, row, prefix, true);
                    assert_eq!(
                        answer.as_ref().map(|path| path
                            .iter()
                            .map(|s| ast.symbols().as_str(*s))
                            .collect::<Vec<_>>()),
                        Ok(vec!["acme", "detail"]),
                        "{tag} {role:?} at {}",
                        start + offset,
                    );
                }
            })
            .unwrap();
        assert_eq!(shard.outcome.status, slip_model::Status::Ok);
        assert_eq!(checked, Some(()));
    }
}

/// WP-218 probe. An arbitrary generated opening may shift a token paste,
/// but the exact in-place opening keeps its original line.
#[test]
fn wp218_position_builtin_in_place() {
    wp218_in_place_macro_geometry(
        include_str!("../../../../evidence/218-pin-census/repros/position-builtin/main.cpp"),
        include_str!("../../../../evidence/218-pin-census/repros/position-builtin/dep/lookup.h"),
        None,
    );
}

#[test]
fn wp218_macro_state_in_place() {
    wp218_in_place_macro_geometry(
        include_str!("../../../../evidence/218-pin-census/repros/macro-state/main.cpp"),
        include_str!("../../../../evidence/218-pin-census/repros/macro-state/dep/lookup.h"),
        Some("acme"),
    );
}

#[test]
fn wp218_rehomed_child_macro_state_in_place() {
    wp218_in_place_macro_geometry(
        include_str!("../../../../evidence/218-pin-census/repros/macro-state-child/main.cpp"),
        include_str!("../../../../evidence/218-pin-census/repros/macro-state-child/dep/lookup.h"),
        Some("VALUE"),
    );
}

fn wp218_in_place_macro_geometry(source: &str, header: &str, macro_state: Option<&str>) {
    use slip_kiln::kiln::ast::written_refs::RefRole;
    use slip_kiln::kiln::ast::{NewNs, NsCounterfactual, NsRef, NsViewError, resolve_ns_path};
    use slip_kiln::kiln::requal::{RequalSession, respell_admissible_projected};

    let scratch = case_scratch::Scratch::from_root(common::work_root, "wp218-position").unwrap();
    let tree = Tree::new(
        &scratch,
        "before",
        &[("m.cpp", source.as_bytes()), ("dep/lookup.h", header.as_bytes())],
    )
    .unwrap();
    let observer = tree.observer("m.cpp", "c++17", &[]);
    let mut options = ParseOptions::default();
    options.written = true;
    options.pp_record = true;
    let (shard, checked) = tree
        .parse(&observer, &options, |unit| {
            assert_eq!(unit.errors(), 0);
            let ast = unit.ast();
            let file = unit.main_file().unwrap();
            let legacy = ast.symbols().intern("legacy");
            let acme = ast.symbols().intern("acme");
            let detail = ast.symbols().intern("detail");
            let root = ast
                .namespace_defs()
                .find(|opening| {
                    ast.decls.get(opening.decl).name().as_ident() == Some(legacy)
                        && unit
                            .sm()
                            .offset_of(opening.namespace_kw)
                            .is_some_and(|(fid, _)| fid == file)
                })
                .unwrap()
                .decl;
            let child = ast
                .namespace_defs()
                .find(|opening| ast.decls.get(opening.decl).name().as_ident() == Some(detail))
                .unwrap()
                .decl;
            let cf = NsCounterfactual {
                new_ns: &[NewNs { parent: NsRef::Real(ast.tu), name: acme, inline: false }],
                rehome_ns: &[(child, NsRef::New(0))],
                ..NsCounterfactual::NONE
            };
            assert_eq!(
                resolve_ns_path(ast, &cf, NsRef::Real(ast.tu), &[acme, detail]),
                Err(if let Some(name) = macro_state {
                    NsViewError::MacroStateDiffers(ast.symbols().intern(name))
                } else {
                    NsViewError::PositionBuiltin
                })
            );
            let session = RequalSession::with_retained_openings(
                ast,
                unit.sm(),
                unit.pp_record().unwrap(),
                &[root],
                acme,
                &[],
            )
            .unwrap();
            let start = source.find("detail::f(S{})").unwrap() as u32;
            for (offset, role, prefix) in [(8, RefRole::Expr, 1), (10, RefRole::Type, 0)] {
                let (row, _) = ast
                    .written_refs
                    .iter()
                    .find(|(_, row)| {
                        row.role == role
                            && unit.sm().offset_of(row.range.lo) == Some((file, start + offset))
                    })
                    .unwrap();
                assert_eq!(
                    respell_admissible_projected(&session, row, prefix, true),
                    Ok(vec![acme, detail])
                );
            }
        })
        .unwrap();
    assert_eq!(shard.outcome.status, slip_model::Status::Ok);
    assert_eq!(checked, Some(()));
}
