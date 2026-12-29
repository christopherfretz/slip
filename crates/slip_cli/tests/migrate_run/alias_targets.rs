//! The target of an owned namespace alias of the moving namespace
//! (`docs/design/09-namespace-migration.md` §7 U3). It names the side of the
//! split that everything reached through the alias is on. Where both sides
//! are reached it is kept, and the uses that move are written in full.
//!
//! Every program returns 7 before and after the move, as C++20 and C++23.
use super::built::with_linker;
use super::wp571_split::{LADDERS, Run, migrate_at};
use super::wp584_compilers::code_at;
use super::wp630_flipped_value::hand_image;
use super::wp630_known_base::{both_gcc, migrated_with};
use super::wp636_stays::causes;
use super::*;

const JUDGED: &[&str] = &["--judged-control"];
const STANDARDS: [&str; 2] = ["c++20", "c++23"];

/// The owned part, which moves.
const OWNED: &str = "#pragma once
namespace legacy::in { struct A { int v = 7; }; inline int f() { return 7; } inline int g(A a) { return a.v; } }
";
/// A read-only part of the same namespace, which stays.
const PART: &str = "#pragma once
namespace legacy::in { struct D { int v = 7; }; inline int d() { return 7; } }
";

/// Migrates `main` behind both headers (`dep` is the read-only one) and `more`.
fn run(at: (&str, &str), options: &[&str], dep: &str, main: &str, more: &[(&str, &str)]) -> Run {
    let (tag, standard) = at;
    let tag = format!("alias-{tag}-{standard}{}", options.concat());
    let main = format!("#include \"dep/d.h\"\n#include \"h.h\"\n{main}");
    let mut files = vec![("dep/d.h", dep), ("h.h", OWNED)];
    files.extend(more);
    let run = migrate_at(standard, &tag, &main, &files, "", options, None);
    assert_eq!(run.code, 7, "{tag}");
    run
}

/// The units that stay in a published image, by name.
fn held(run: &Run) -> Vec<&str> {
    let summary = &run.summary;
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let census = summary.get("stayer_census").unwrap();
    // An ordinary run has only the count.
    let Some(rows) = census.get("rows").and_then(Value::as_array) else {
        assert_eq!(get_u64(census, "stayers"), Some(0));
        return Vec::new();
    };
    rows.iter().map(|row| get_str(row, "name").unwrap()).collect()
}

/// The new lines of the published image, without those of `h.h`.
fn written(run: &Run) -> Vec<&str> {
    let lines = run.patch.lines().filter_map(|l| l.strip_prefix('+'));
    lines.filter(|l| !l.starts_with("++") && !l.starts_with("namespace acme::in {")).collect()
}

/// Everything moves, and `lines` are the new lines.
#[track_caller]
fn whole(tag: &str, options: &[&str], dep: &str, main: &str, lines: &[&str]) {
    for standard in STANDARDS {
        let run = run((tag, standard), options, dep, main, &[]);
        assert!(held(&run).is_empty(), "{tag} {standard}: {:?}", held(&run));
        assert!(run.patch.contains("+namespace acme::in {"), "{tag} {standard}: {}", run.patch);
        assert_eq!(written(&run), lines, "{tag} {standard}");
    }
}

/// The judged control publishes nothing.
#[track_caller]
fn refused(tag: &str, dep: &str, main: &str, more: &[(&str, &str)]) {
    for standard in STANDARDS {
        let run = run((tag, standard), JUDGED, dep, main, more);
        let stop = get_str(&run.summary, "stop_reason");
        assert_eq!((stop, &*run.patch), (Some("base_verified"), ""), "{tag} {standard}");
    }
}

const USE: &str = "int main() { return L::f(); }\n";
const MIXED: &str = "int main() { return L::d() == 7 ? L::f() : 1; }\n";
const MIXED_AFTER: &str = "int main() { return L::d() == 7 ? ::acme::in::f() : 1; }";

#[test]
fn an_alias_that_reaches_only_movers_names_the_new_namespace() {
    let main = format!("namespace L = legacy::in;\n{USE}");
    let lines = ["namespace L = acme::in;"];
    whole("movers", JUDGED, "", &main, &lines);
    whole("movers-ordinary", &[], "", &main, &lines);
    // Also where a part of the namespace stays.
    whole("movers-part", JUDGED, PART, &main, &lines);
    whole("movers-part", LADDERS, PART, &main, &lines);
    whole("unused", JUDGED, "", "namespace L = legacy::in;\nint main() { return 7; }\n", &lines);
    let rooted = "namespace L = ::legacy::in;\nint main() { return L::g(L::A{}); }\n";
    whole("rooted", JUDGED, "", rooted, &["namespace L = ::acme::in;"]);
}

/// A dependency opens both the old and the new namespace, which is ordinary for a
/// destination that exists already.
#[test]
fn an_alias_moves_into_a_namespace_that_a_dependency_opens_too() {
    let populated = format!("{PART}namespace acme::in {{ inline int z() {{ return 50; }} }}\n");
    let main = format!("namespace L = legacy::in;\n{USE}");
    let lines = ["namespace L = acme::in;"];
    whole("movers-destination", JUDGED, &populated, &main, &lines);
    whole("movers-destination", LADDERS, &populated, &main, &lines);
    whole("movers-destination", &[], &populated, &main, &lines);
    // `h` is in both parts of the dependency: its use keeps the alias, so that it still
    // names the old one, and the use that moves is written in full.
    let both = "namespace legacy::in { inline int h() { return 0; } }
namespace acme::in { inline int h() { return 50; } }
";
    let main = "namespace L = legacy::in;\nint main() { return L::h() + L::f(); }\n";
    let kept = "int main() { return L::h() + ::acme::in::f(); }";
    whole("both-destination", JUDGED, both, main, &[kept]);
    let main = "namespace L = legacy::in;\nint main() { return L::h() + 7; }\n";
    whole("both-stayers", JUDGED, both, main, &[]);
}

/// The dependency opens both namespaces, and `h(int)` is in both of them. An alias at the new
/// one would call the other `h`, and would find no `k`.
#[test]
fn an_alias_of_a_namespace_shared_at_both_ends_follows_each_use() {
    let both = "namespace legacy::in { struct Old {}; inline int k(Old) { return 3; }
inline int h(int) { return 1; } }
namespace acme::in { inline int h(int) { return 4; } }
";
    let program = |body: &str| {
        format!(
            "namespace legacy::in {{ int g(int) {{ return 7; }} }}\n\
             namespace L = legacy::in;\nint main() {{ return {body}; }}\n"
        )
    };
    let alias = "namespace L = acme::in;";
    for (tag, body, after) in [
        ("moved", "L::g(0)", None),
        ("both", "L::h(0) + 6", Some("L::h(0) + 6")),
        ("gone", "L::k({}) + 4", Some("L::k({}) + 4")),
        ("gone-named", "L::k(L::Old{}) + 4", Some("L::k(L::Old{}) + 4")),
        (
            "mixed",
            "L::k({}) + L::h(0) - 4 + L::g(0)",
            Some("L::k({}) + L::h(0) - 4 + ::acme::in::g(0)"),
        ),
    ] {
        let line = after.filter(|a| *a != body).map(|a| format!("int main() {{ return {a}; }}"));
        let mut lines = vec![];
        if after.is_none() {
            lines.push(alias);
        }
        lines.extend(line.as_deref());
        whole(&format!("shared-{tag}"), JUDGED, both, &program(body), &lines);
        whole(&format!("shared-{tag}"), LADDERS, both, &program(body), &lines);
    }
}

/// In a block an alias of a namespace that has a part that stays is kept, and the uses
/// that move are written in full.
#[test]
fn an_alias_in_a_block_is_kept_beside_a_part_that_stays() {
    let populated = format!("{PART}namespace acme::in {{ inline int z() {{ return 50; }} }}\n");
    let alias = "namespace L = legacy::in;";
    let call = "int main() { return t(); }";
    let generic = "int main() { return t(legacy::in::A{}); }";
    let template = "template <class T> int t(T x)";
    for (tag, function, main) in [
        ("call", format!("int t() {{ {alias} return L::f(); }}"), call),
        ("chain", format!("int t() {{ {alias} namespace M = L; return M::f(); }}"), call),
        (
            "constant",
            format!("int t() {{ {alias} char c[sizeof(L::A)]; return sizeof c + 3; }}"),
            call,
        ),
        ("dependent", format!("{template} {{ {alias} return L::g(x); }}"), generic),
        (
            "uninstantiated",
            format!("{template} {{ {alias} return L::g(x); }}"),
            "int main() { return 7; }",
        ),
        ("directive", format!("int t() {{ {alias} using namespace L; return f(); }}"), call),
        ("using", format!("int t() {{ {alias} using L::f; return f(); }}"), call),
        (
            "lambda",
            format!("int t() {{ {alias} return [](auto x) {{ return L::g(x); }}(L::A{{}}); }}"),
            call,
        ),
        (
            "local",
            format!("int t() {{ {alias} struct S {{ int v = L::f(); }}; return S{{}}.v; }}"),
            call,
        ),
        (
            "local-template",
            format!(
                "{template} {{ {alias} struct S {{ int v = L::g(T{{}}); }}; return S{{}}.v; }}"
            ),
            generic,
        ),
        (
            "moved",
            format!("namespace legacy {{ int t() {{ {alias} return L::f(); }} }}"),
            "int main() { return legacy::t(); }",
        ),
    ] {
        for standard in STANDARDS {
            let main = format!("{function}\n{main}\n");
            let tag = format!("block-{tag}");
            let run = run((&tag, standard), JUDGED, &populated, &main, &[]);
            assert!(held(&run).is_empty(), "{tag} {standard}: {:?}", held(&run));
            assert!(run.patch.contains("+namespace acme::in {"), "{tag} {standard}: {}", run.patch);
            let kept = !written(&run).iter().any(|line| line.contains("namespace L = acme"));
            assert!(kept, "{tag} {standard}: {}", run.patch);
        }
    }
}

/// A template argument that is written through the alias keeps the explicit specialization
/// that it selects: the primary template gives 50.
#[test]
fn a_template_argument_through_an_alias_selects_the_same_specialization() {
    let types = "#pragma once\nnamespace legacy { struct M {}; struct Class {}; }\n";
    let stays = "#pragma once\nnamespace dep { struct Class {}; }\n";
    for (tag, target, code, call) in [
        ("parameter", "legacy", "int h(K<L::Class> k) { return k.get(); }", "{}"),
        ("variable", "legacy", "inline K<L::Class> v; int h() { return v.get(); }", ""),
        ("stays", "dep", "int h(K<L::Class> k) { return k.get(); }", "{}"),
    ] {
        let main = format!(
            "#include \"types.h\"\nnamespace L = {target};\n\
             template <class R> constexpr int Q = 50;\n\
             template <> constexpr int Q<::{target}::Class> = 7;\n\
             template <class R> struct K {{ int get() const {{ return Q<R>; }} }};\n\
             namespace legacy {{\n{code}\nM m;\n}}\nint main() {{ return legacy::h({call}); }}\n"
        );
        for standard in STANDARDS {
            let at = (&*format!("argument-{tag}"), standard);
            let run = run(at, JUDGED, stays, &main, &[("types.h", types)]);
            assert!(held(&run).is_empty(), "{tag} {standard}: {:?}", held(&run));
            let turned = run.patch.contains("+namespace L = ::acme;\n");
            assert_eq!(turned, target == "legacy", "{tag} {standard}: {}", run.patch);
            assert!(run.patch.contains("+namespace acme {\n"), "{tag} {standard}: {}", run.patch);
        }
    }
}

/// The alias keeps the part that stays, and only its uses that move change.
#[test]
fn an_alias_that_reaches_both_sides_is_kept() {
    let main = format!("namespace L = legacy::in;\n{MIXED}");
    whole("mixed", JUDGED, PART, &main, &[MIXED_AFTER]);
    whole("mixed", LADDERS, PART, &main, &[MIXED_AFTER]);
    // The destination has a namespace of the same name beside it.
    let populated = format!("{PART}namespace acme::in {{ inline int z() {{ return 50; }} }}\n");
    whole("mixed-destination", JUDGED, &populated, &main, &[MIXED_AFTER]);
    // `acme` finds another namespace where the use is written.
    let captured = format!("{PART}namespace app::acme::in {{ inline int f() {{ return 50; }} }}\n");
    let main = "namespace L = legacy::in;
namespace app { int t() { return L::d() == 7 ? L::f() : 1; } }
int main() { return app::t(); }
";
    let line = "namespace app { int t() { return L::d() == 7 ? ::acme::in::f() : 1; } }";
    whole("mixed-captured", JUDGED, &captured, main, &[line]);
    // The using-declaration is a use through the alias like any other.
    let main = "namespace L = legacy::in;
using L::f; using L::d;
int main() { return d() == 7 ? f() : 1; }
";
    whole("mixed-using", JUDGED, PART, main, &["using ::acme::in::f; using L::d;"]);
}

/// A directive through a kept alias still brings the part that stays. The same shape as
/// `wp351_relative_target_through_an_alias_is_kept`, here with its value.
#[test]
fn a_directive_through_a_kept_alias_brings_what_stays() {
    let main = "using namespace legacy;
namespace L = in;
using namespace L;
int main() { return d() == 7 ? f() : 1; }
";
    let line = "int main() { return d() == 7 ? ::acme::in::f() : 1; }";
    whole("kept-directive", JUDGED, PART, main, &[line]);
    whole("kept-directive", LADDERS, PART, main, &[line]);
    whole("kept-directive", &[], PART, main, &[line]);
}

#[test]
fn an_alias_that_reaches_only_stayers_is_kept() {
    let part = "namespace L = legacy::in;\nint main() { return L::d(); }\n";
    whole("stayers", JUDGED, PART, part, &[]);
    // Nothing is reached through it, and a part of the namespace stays.
    let unused = "namespace L = legacy::in;\nint main() { return legacy::in::f(); }\n";
    whole("unused-part", JUDGED, PART, unused, &["int main() { return acme::in::f(); }"]);
}

/// The part that stays is owned here, held by the policy, and the alias is written in the
/// opening that moves. It goes with its text, and its use that stays is written in full. In
/// the second program another `acme` is found first where the names are used, and the judged
/// control ends with names from the root, as it does without the alias.
#[test]
fn an_alias_in_a_moved_opening_beside_a_unit_that_stays_goes_with_its_text() {
    let before = "namespace legacy { namespace vfs { int moving() { return 3; } int f(); } namespace route = vfs; }
int legacy::route::f() { return 7; }
";
    let moved = "namespace acme { namespace vfs { int moving() { return 3; } }} namespace legacy { \
                 namespace vfs { int f(); }} namespace acme { namespace vfs { } namespace route = vfs; }";
    let define = "int legacy::vfs::f() { return 7; }";
    let published = |tag: &str, options: &[&str], uses: &str, after: &str| {
        for standard in STANDARDS {
            let tag = format!("alias-owned-part-{tag}-{standard}{}", options.concat());
            let (main, policy) = (format!("{before}{uses}"), "stay legacy::vfs::f\n");
            let run = migrate_at(standard, &tag, &main, &[], policy, options, None);
            assert_eq!(run.code, 7, "{tag}");
            assert_eq!(get_str(&run.summary, "stop_reason"), Some("refusal_free"), "{tag}");
            assert_eq!(written(&run), [moved, define, after], "{tag}");
        }
    };
    let uses = "int main() { return legacy::route::f() + legacy::vfs::moving() - 3; }\n";
    let after = "int main() { return legacy::vfs::f() + acme::vfs::moving() - 3; }";
    for options in [JUDGED, LADDERS, &[]] {
        published("plain", options, uses, after);
    }
    let uses = "namespace app::acme::vfs { int moving() { return 50; } int f() { return 50; } }
namespace app { int t() { return legacy::route::f() + legacy::vfs::moving() - 3; } }
int main() { return app::t(); }
";
    let after =
        "namespace app { int t() { return legacy::vfs::f() + ::acme::vfs::moving() - 3; } }";
    published("hidden", JUDGED, uses, after);
}

/// A chain is decided by what is reached through its end.
#[test]
fn an_alias_of_an_alias_follows_it() {
    let chain = "namespace L0 = legacy::in;\nnamespace L = L0;\n";
    let lines = ["namespace L0 = acme::in;"];
    whole("chain", JUDGED, "", &format!("{chain}{USE}"), &lines);
    whole("chain-part", JUDGED, PART, &format!("{chain}{USE}"), &lines);
    whole("chain-mixed", JUDGED, PART, &format!("{chain}{MIXED}"), &[MIXED_AFTER]);
    // The first directive stands before the alias that is turned, and finds another one.
    let main = "namespace other { int g() { return 0; } }
namespace L = other;
namespace app {
using namespace L;
namespace L = legacy::in;
using namespace L;
int t() { return g() + f() + L::f() - 7; }
}
int main() { return app::t(); }
";
    whole("chain-directive-ahead", JUDGED, "", main, &["namespace L = acme::in;"]);
}

/// A namespace alias has no linkage: the same line in two files is two aliases.
#[test]
fn two_files_decide_their_aliases_apart() {
    let main =
        "namespace L = legacy::in;\nint u();\nint main() { return u() == 7 ? L::f() : 1; }\n";
    let other = "#include \"dep/d.h\"\nnamespace L = legacy::in;\nint u() { return L::d(); }\n";
    for standard in STANDARDS {
        let run = run(("files", standard), JUDGED, PART, main, &[("u.cpp", other)]);
        assert!(held(&run).is_empty(), "{:?}", held(&run));
        assert_eq!(written(&run), ["namespace L = acme::in;"]);
        assert!(!run.patch.contains("u.cpp"), "{}", run.patch);
    }
}

/// One header, read by a unit that knows the part that stays and by one that does not.
/// What is reached in either decides for both.
#[test]
fn an_alias_in_a_header_has_one_target_for_all_its_readers() {
    let header = "#pragma once\n#include \"h.h\"\nnamespace L = legacy::in;\n";
    let main = "#include \"al.h\"\nint u();\nint main() { return u() == 7 ? L::f() : 1; }\n";
    for standard in STANDARDS {
        let one = "#include \"al.h\"\nint u() { return L::g(L::A{}); }\n";
        let files = [("al.h", header), ("u.cpp", one)];
        let moved = run(("header", standard), JUDGED, PART, main, &files);
        assert!(held(&moved).is_empty(), "{:?}", held(&moved));
        assert_eq!(written(&moved), ["namespace L = acme::in;"]);

        let header = header.replace("#include \"h.h\"", "#include \"dep/d.h\"\n#include \"h.h\"");
        let one = "#include \"al.h\"\nint u() { return L::d(); }\n";
        let files = [("al.h", &*header), ("u.cpp", one)];
        let kept = run(("header-mixed", standard), JUDGED, PART, main, &files);
        assert!(held(&kept).is_empty(), "{:?}", held(&kept));
        assert_eq!(written(&kept), ["int main() { return u() == 7 ? ::acme::in::f() : 1; }"]);
    }
}

/// Declared twice in one file, and beside a using-directive of the same namespace.
#[test]
fn an_alias_declared_again_and_beside_a_directive_moves_whole() {
    let alias = "namespace L = legacy::in;\n";
    let moved = "namespace L = acme::in;";
    whole("again", JUDGED, "", &format!("{alias}{alias}{USE}"), &[moved, moved]);
    let again = format!("{alias}{alias}{MIXED}");
    whole("again-mixed", JUDGED, PART, &again, &[MIXED_AFTER]);
    let beside = format!("{alias}using namespace legacy::in;\nint main() {{ return f(); }}\n");
    whole("directive", JUDGED, "", &beside, &[moved, "using namespace acme::in;"]);
}

/// Inside a block that moves the target can stay as it is written. Where another
/// `acme` is found first, it is written from the root.
#[test]
fn an_alias_in_a_moved_block_is_written_from_the_root_when_captured() {
    let main = "namespace legacy { namespace L = legacy::in; int t() { return L::f(); } }
int main() { return legacy::t(); }
";
    let end = "int main() { return acme::t(); }";
    let block = "namespace acme { namespace L = acme::in; int t() { return L::f(); } }";
    whole("block", JUDGED, "", main, &[block, end]);
    let main = "namespace app { namespace L = legacy::in; int t() { return L::f(); } }
int main() { return app::t(); }
";
    let captured = "namespace app::acme::in { inline int f() { return 50; } }\n";
    let line = "namespace app { namespace L = ::acme::in; int t() { return L::f(); } }";
    whole("captured", JUDGED, captured, main, &[line]);
}

/// The judge holds `f` back, because a macro that cannot be edited calls another function
/// from the destination. When nothing moves out of the target, the namespace has no opening
/// in the image, and the alias keeps its old target.
#[test]
fn an_alias_whose_target_is_held_back_keeps_it() {
    let dep = "#pragma once
inline int hit(long) { return 7; }
namespace acme { inline int hit(int) { return 50; } }
#define HIT hit(1)
";
    let rest = "inline int g() { return 0; }";
    for (tag, target, more, use_) in [
        ("whole", "namespace L = legacy::in;", "", "L::f() + legacy::o()"),
        ("chain", "namespace K = legacy;\nnamespace L = K::in;", "", "L::f() + K::o()"),
        ("part", "namespace L = legacy::in;", rest, "L::f() + L::g() + legacy::o()"),
    ] {
        let header = format!(
            "#pragma once\n#include \"dep/d.h\"\nnamespace legacy {{ inline int o() {{ return 0; }} \
             namespace in {{ {more} inline int f() {{ return HIT; }} }} }}\n"
        );
        let main = format!("#include \"h.h\"\n{target}\nint main() {{ return {use_}; }}\n");
        let files = [("dep/d.h", dep), ("h.h", &*header)];
        for standard in STANDARDS {
            let tag = format!("alias-held-{tag}-{standard}");
            let run = migrate_at(standard, &tag, &main, &files, "", LADDERS, None);
            assert_eq!(run.code, 7, "{tag}");
            assert_eq!(held(&run), ["legacy::in::f()"], "{tag}");
            assert!(!run.patch.contains("+namespace L"), "{tag}: {}", run.patch);
            assert!(run.patch.contains("+namespace acme"), "{tag}: {}", run.patch);
        }
    }
}

/// A macro in the moved opening leaves the target without a certified spelling, and a
/// dependent call there names what stays, a second name without one. Each is tried by the
/// judge, and one does not wait for the other. The program returns 7 with each compiler.
#[test]
fn an_alias_beside_another_name_without_a_spelling_moves() {
    let dep = "#pragma once
namespace legacy::sys { template <class T> void swap(T &v) { v += 1; } }
#define SAME(x) x
";
    let gcc = both_gcc();
    let rows = vec![vec![7; gcc.len() + 1]; 2];
    let moved = [
        "namespace acme::in {",
        "template <class T> void s(T &v) { legacy::sys::swap(v); }",
        "namespace L = acme::in;",
    ];
    for call in ["swap(v)", "swap<T>(v)"] {
        let source = format!(
            "#include \"dep/dep.h\"\nnamespace legacy::in {{\n\
             inline int f(int v) {{ return SAME(v); }}\n\
             template <class T> void s(T &v) {{ sys::{call}; }}\n}}\n\
             namespace L = legacy::in;\n\
             int main() {{ int v = 5; L::s(v); return L::f(v) + 1; }}\n"
        );
        for standard in ["c++17", "c++20", "c++23"] {
            let tag = format!("alias-beside-{}-{standard}", call.len());
            let (patch, _, summary, values) =
                migrated_with(&gcc, &tag, standard, JUDGED, &source, dep);
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}: {patch}");
            assert_eq!(values, rows, "{tag}");
            let lines = patch.lines().filter_map(|l| l.strip_prefix('+'));
            let lines: Vec<_> = lines.filter(|l| !l.starts_with("++")).collect();
            assert_eq!(lines, moved.map(|l| l.replace("swap(v)", call)), "{tag}");
        }
    }
}

/// The namespace that moves has another function of the same name in the destination, and
/// one of the two uses through the alias would call it: the image is refused at that use. The
/// engine (WP-884) and the site ladders keep that function then, and move the other one.
#[test]
fn an_alias_through_which_one_use_changes_its_meaning_is_not_published() {
    let _back_out = back_out::back_out();
    let dep = "namespace acme::in { inline int g(int) { return 50; } }\n";
    let source = "#include \"dep/dep.h\"
namespace legacy::in { inline int f() { return 3; } inline int g(long) { return 4; } }
namespace L = legacy::in;
int main() { return L::f() + L::g(1); }
";
    let gcc = both_gcc();
    let row = |value| vec![value; gcc.len() + 1];
    for standard in ["c++17", "c++23"] {
        let tag = format!("alias-one-use-{standard}");
        for (mode, options, end) in [
            ("ordinary", &[][..], "base_verified"),
            ("engine", JUDGED, "refusal_free"),
            ("ladders", LADDERS, "refusal_free"),
        ] {
            let tag = format!("{tag}-{mode}");
            let (patch, _, summary, values) =
                migrated_with(&gcc, &tag, standard, options, source, dep);
            let stop = get_str(&summary, "stop_reason");
            assert_eq!(stop, Some(end), "{tag}: {patch}");
            assert_eq!(patch.is_empty(), end == "base_verified", "{tag}: {patch}");
            if end == "refusal_free" {
                assert!(patch.contains("return ::acme::in::f() + L::g(1);"), "{tag}: {patch}");
            }
            assert!(values.iter().all(|values| *values == row(7)), "{tag}: {values:?}");
        }
        let (verdict, findings, values) = hand_image(&gcc, &tag, standard, source, dep);
        assert_eq!(values, row(53), "{tag}: the edit changes the value");
        assert_eq!(verdict, "not_verified", "{tag}");
        assert_eq!(findings, ["changed main()"], "{tag}");
    }
}

/// One line is read twice, and `legacy::v` is `legacy::inner::v` where an alias is in scope.
/// The planner proposes `acme::v` for both readings, which is wrong for the first: the program
/// would return 11 and not 21. A WRONG PROPOSAL THAT THE COMPARISON REFUTES IS THE DESIGN, so
/// the comparison must keep refusing this image. If this test turns, the planner has to be
/// changed and not the judge. The site ladders are refused the same line, and then find
/// another image, which is right.
#[test]
fn an_alias_that_makes_one_line_two_names_is_refused_by_the_judge() {
    let _back_out = back_out::back_out();
    let body = "inline int g() { return legacy::v; }\n";
    let source = "namespace legacy { inline int v = 1; namespace inner { inline int v = 2; } }
namespace other { namespace legacy = ::legacy::inner; }
namespace other {
#include \"body.inc\"
}
#include \"body.inc\"
int main() { return other::g() * 10 + g(); }
";
    let gcc = both_gcc();
    // What the program in `src` returns with each compiler, or its image `vfs` with Clang.
    let values = |standard: &str, src: &Path| {
        let main = src.join("a.cpp");
        let mut row: Vec<_> = gcc
            .iter()
            .map(|gcc| code_at(standard, src, with_linker(gcc), &main).unwrap())
            .collect();
        row.push(clang_runs_standard(standard, &main, &src.join("program"), None));
        row
    };
    for standard in STANDARDS {
        let root = test_root(&format!("alias-twice-{standard}-wrong"));
        let wrong = source.replacen("namespace legacy", "namespace acme", 1);
        let wrong = wrong.replace("::legacy::inner", "::acme::inner");
        fs::write(root.join("a.cpp"), wrong).unwrap();
        fs::write(root.join("body.inc"), body.replace("legacy", "acme")).unwrap();
        assert_eq!(values(standard, &root), vec![11; gcc.len() + 1], "{standard}: the wrong image");
        for (mode, options, end) in [
            ("engine", JUDGED, "base_verified"),
            ("ordinary", &[][..], "base_verified"),
            ("ladders", LADDERS, "refusal_free"),
        ] {
            let tag = format!("alias-twice-{standard}-{mode}");
            let after = std::cell::RefCell::new(None);
            let (patch, _, summary) = wp343_run_standard(
                &test_root(&tag),
                &tag,
                standard,
                &[("a.cpp", source), ("body.inc", body)],
                &["a.cpp"],
                false,
                None,
                options,
                &|src, vfs| {
                    assert_eq!(values(standard, src), vec![21; gcc.len() + 1], "{tag}: before");
                    if vfs.exists() {
                        let program = src.join("program");
                        let main = src.join("a.cpp");
                        let code = clang_runs_standard(standard, &main, &program, Some(vfs));
                        after.replace(Some(code));
                    }
                },
            );
            assert_eq!(get_str(&summary, "stop_reason"), Some(end), "{tag}: {patch}");
            assert_eq!(patch.is_empty(), end == "base_verified", "{tag}: {patch}");
            // Without an edit there can be an image all the same.
            let after = after.take();
            assert!(after == Some(21) || after.is_none() && patch.is_empty(), "{tag}: {after:?}");
            if mode != "ordinary" {
                let report = format!("{summary:?}");
                for name in ["refers to legacy::inner::v", "refers to acme::v"] {
                    assert!(report.contains(name), "{tag}: {report}");
                }
            }
        }
    }
}

/// Migrates two units that read the alias in `al.inc` below another namespace, `first` in
/// `m.cpp` and `second` in `b.cpp`. `ends` has for each mode how the run ends, what moves, and
/// what stays (an ordinary run has only the count).
#[track_caller]
fn one_alias_line_below_two_namespaces(
    tag: &str,
    header: &str,
    alias: &str,
    (first, second): ([&str; 3], [&str; 3]),
    policy: &str,
    ends: [(&[&str], &str, u64, &[&str]); 3],
) {
    let line = format!("{alias}\ninline int u() {{ return L::f(); }}\n");
    let unit = |[open, close, value]: [&str; 3], name: &str, or: &str| {
        format!(
            "#include \"h.h\"\n{open}\n#include \"al.inc\"\n{close}\nint t();\n\
             int {name}() {{ return {value}{or}; }}\n"
        )
    };
    let main = unit(first, "main", " == 7 ? t() : 1");
    let files = [("h.h", header), ("al.inc", &*line), ("b.cpp", &unit(second, "t", ""))];
    for (options, end, movers, stay) in ends {
        for standard in STANDARDS {
            let tag = format!("alias-{tag}-{standard}{}", options.concat());
            let run = migrate_at(standard, &tag, &main, &files, policy, options, None);
            assert_eq!(run.code, 7, "{tag}");
            assert_eq!(get_str(&run.summary, "stop_reason"), Some(end), "{tag}: {}", run.patch);
            let census = run.summary.get("stayer_census").unwrap();
            assert_eq!(get_u64(census, "movers"), Some(movers), "{tag}: {}", run.patch);
            assert_eq!(run.patch.is_empty(), movers == 0, "{tag}");
            if !stay.is_empty() {
                assert_eq!(held(&run), stay, "{tag}");
            }
        }
    }
}

/// One line is an alias of what moves in one unit and of what stays in the other. An image
/// with both aliases at the new namespace has a wrong use in the first unit. In the second one
/// only the alias is wrong, and nothing it named has arrived. That finding tells the
/// run which side to leave.
#[test]
fn one_alias_line_with_a_target_that_stays_in_another_unit_moves_the_rest() {
    let _back_out = back_out::back_out();
    let header = "#pragma once
namespace legacy { namespace in { inline int f() { return 7; } }
namespace sub { namespace in { inline int f() { return 7; } } } }
";
    let stay: &[&str] = &["legacy::sub::u()", "legacy::sub::in::f()", "legacy::sub::L"];
    one_alias_line_below_two_namespaces(
        "one-stays",
        header,
        "namespace L = in;",
        (
            ["namespace legacy {", "}", "legacy::u()"],
            ["namespace legacy { namespace sub {", "} }", "legacy::sub::u()"],
        ),
        "stay legacy::sub::in::f()\n",
        [
            (JUDGED, "refusal_free", 3, stay),
            (LADDERS, "refusal_free", 3, stay),
            (&[], "refusal_free", 3, &[]),
        ],
    );
}

const OTHER: &str = "#pragma once
namespace legacy { namespace in { inline int f() { return 7; } }
namespace sub { namespace in { inline int f() { return 7; } } } }
namespace app { namespace legacy { namespace in { inline int f() { return 7; } } } }
";
const TARGET: &str = "namespace L = legacy::in;";

/// The line names another namespace in the second unit, which does not move at all. The judged
/// control and the site ladders leave `f`. A STATED LIMIT, not wanted behaviour: the ordinary
/// mode moves nothing.
#[test]
fn limit_one_alias_line_that_names_another_namespace_in_another_unit() {
    let _back_out = back_out::back_out();
    let moved: &[&str] = &["legacy::in::f()"];
    one_alias_line_below_two_namespaces(
        "other-outside",
        OTHER,
        TARGET,
        (["namespace one {", "}", "one::u()"], ["namespace app {", "}", "app::u()"]),
        "",
        [
            (JUDGED, "refusal_free", 1, moved),
            (LADDERS, "refusal_free", 1, moved),
            (&[], "base_verified", 0, &[]),
        ],
    );
}

/// The same with both openings in one unit. The ordinary mode moves nothing, also where a
/// dependency opens the new namespace, a STATED LIMIT: there `f` alone stayed before aliases
/// moved.
#[test]
fn one_alias_line_that_names_two_namespaces_in_one_unit_holds_only_its_target() {
    let _back_out = back_out::back_out();
    let main = "#include \"dep/d.h\"\n#include \"h.h\"\nnamespace one {\n#include \"al.inc\"\n}\n\
                namespace app {\n#include \"al.inc\"\n}\n\
                int main() { return one::u() == 7 ? app::u() : 1; }\n";
    let line = format!("{TARGET}\ninline int u() {{ return L::f(); }}\n");
    let open = "#pragma once\nnamespace acme::in { struct Other {}; }\n";
    for (dep, header) in [("alone", ""), ("opened", open)] {
        for standard in STANDARDS {
            for (options, end) in
                [(JUDGED, "refusal_free"), (LADDERS, "refusal_free"), (&[][..], "base_verified")]
            {
                let tag = format!("alias-two-openings-{dep}-{standard}{}", options.concat());
                let files = [("dep/d.h", header), ("h.h", OTHER), ("al.inc", &*line)];
                let run = migrate_at(standard, &tag, main, &files, "", options, None);
                assert_eq!(run.code, 7, "{tag}");
                let stop = get_str(&run.summary, "stop_reason");
                assert_eq!(stop, Some(end), "{tag}: {}", run.patch);
                assert_eq!(run.patch.is_empty(), end == "base_verified", "{tag}: {}", run.patch);
                if end == "refusal_free" {
                    assert_eq!(held(&run), ["legacy::in::f()"], "{tag}");
                    assert!(run.patch.contains("namespace acme"), "{tag}: {}", run.patch);
                }
            }
        }
    }
}

/// `b.cpp` sees the alias and what stays, and only an empty opening of what moves. For it the
/// alias names a namespace without anything it named, as in
/// `one_alias_line_with_a_target_that_stays_in_another_unit_moves_the_rest`, and the alias is
/// refused although nothing uses it there. A STATED LIMIT, not wanted behaviour: `f` stays with
/// it. `o` moves, and with a member that moves in that opening everything does. C++17, C++20
/// and C++23.
#[test]
fn limit_an_alias_that_a_unit_sees_without_anything_that_arrived() {
    let _back_out = back_out::back_out();
    let main = "#include \"al.h\"\n#include \"m.h\"\nint t();\n\
                int main() { return L::f() == 7 ? t() : 1; }\n";
    let more = "#pragma once\nnamespace legacy::in { inline int f() { return 7; } }\n";
    for (tag, member, movers) in [("empty", "", 1), ("class", "struct Z {};", 3)] {
        let header = format!(
            "#pragma once\nnamespace legacy::in {{ inline int st() {{ return 7; }} }}\n\
             namespace legacy::in {{ {member} }}\nnamespace L = legacy::in;\n"
        );
        let unit = "#include \"al.h\"\nint t() { return 7; }\n";
        let other = "namespace legacy { int o() { return 7; } }\n";
        let files = [("al.h", &*header), ("m.h", more), ("b.cpp", unit), ("o.cpp", other)];
        for options in [JUDGED, LADDERS, &[]] {
            for standard in ["c++17", "c++20", "c++23"] {
                let tag = format!("alias-unseen-{tag}-{standard}{}", options.concat());
                let policy = "stay legacy::in::st()\n";
                let run = migrate_at(standard, &tag, main, &files, policy, options, None);
                assert_eq!(run.code, 7, "{tag}");
                let census = run.summary.get("stayer_census").unwrap();
                let end = (get_str(&run.summary, "stop_reason"), get_u64(census, "movers"));
                assert_eq!(end, (Some("refusal_free"), Some(movers)), "{tag}: {}", run.patch);
                assert!(run.patch.contains("+namespace acme { int o()"), "{tag}: {}", run.patch);
            }
        }
    }
}

/// The new namespace is not declared before the alias. It keeps its old target, and with it
/// the unit that it holds.
#[test]
fn an_alias_before_the_owned_opening_holds_a_unit() {
    let _back_out = back_out::back_out();
    let header = "#pragma once\n#include \"dep/d.h\"\nnamespace L = legacy::in;\n";
    let source = "#include \"al.h\"\n#include \"h.h\"\nint main() { return L::f(); }\n";
    let files = [("dep/d.h", PART), ("h.h", OWNED), ("al.h", header)];
    for standard in STANDARDS {
        for options in [JUDGED, LADDERS] {
            let tag = format!("alias-early-{standard}{}", options.concat());
            let run = migrate_at(standard, &tag, source, &files, "", options, None);
            assert_eq!(held(&run), ["legacy::in::f()"], "{tag}");
            assert!(!run.patch.contains("namespace L"), "{tag}: {}", run.patch);
            assert_eq!(run.code, 7, "{tag}");
        }
    }
}

/// The target is written by a macro, or a using-directive names an alias whose uses move while
/// a part of the namespace stays. The alias is kept with the unit that it holds, and the rest
/// moves.
#[test]
fn an_alias_that_cannot_be_turned_holds_a_unit() {
    let _back_out = back_out::back_out();
    for (tag, dep, main) in [
        ("macro-target", "", &*format!("#define NS legacy::in\nnamespace L = NS;\n{USE}")),
        ("macro-body", "", &format!("#define AL namespace L = legacy::in;\nAL\n{USE}")),
        // The directive names both parts before the move and one after it.
        (
            "directive",
            PART,
            "namespace L = legacy::in;\nusing namespace L;\nint main() { return f(); }\n",
        ),
    ] {
        for standard in STANDARDS {
            let run = run((tag, standard), JUDGED, dep, main, &[]);
            assert_eq!(held(&run), ["legacy::in::f()"], "{tag} {standard}");
            assert!(!run.patch.contains("m.cpp"), "{tag} {standard}: {}", run.patch);
        }
    }
}

/// A STATED LIMIT, not wanted behaviour, where the judged control publishes nothing: one
/// dependent use names both sides.
#[test]
fn limit_a_dependent_use_of_both_sides_publishes_nothing() {
    let _back_out = back_out::back_out();
    let part = format!("{PART}namespace legacy::in {{ inline int g(D a) {{ return a.v; }} }}\n");
    let main = "namespace L = legacy::in;
template <class T> int t(T x) { return L::g(x); }
int main() { return t(legacy::in::D{}) == 7 ? t(legacy::in::A{}) : 1; }
";
    refused("dependent", &part, main, &[]);
}

/// A member of the destination has the name of a mover, which stays. The same without an alias.
#[test]
fn a_member_that_the_destination_has_stays_with_an_alias_as_without() {
    let _back_out = back_out::back_out();
    let clash = "namespace acme::in { inline int f() { return 50; } }\n";
    let alias = format!("namespace L = legacy::in;\n{USE}");
    for (tag, main) in [("clash", &*alias), ("alone", "int main() { return legacy::in::f(); }\n")] {
        for standard in STANDARDS {
            let run = run((&format!("clash-{tag}"), standard), JUDGED, clash, main, &[]);
            assert_eq!(held(&run), ["legacy::in::f()"], "{tag} {standard}: {}", run.patch);
        }
    }
}

/// A STATED LIMIT, not wanted behaviour. A dependent call in a header has two candidates, and
/// both stay. Nothing is written there, so no reader answers for the place and the gate refuses
/// the image. All that the reader of the header reads stays (WP-884). The same without an alias.
#[test]
fn limit_a_dependent_call_of_two_stayers_in_a_header_publishes_nothing() {
    let _back_out = back_out::back_out();
    let part = "#pragma once\nnamespace legacy::in { inline int k(long) { return 7; } inline int k(void *) \
                { return 1; } }\n";
    for (tag, alias, name) in
        [("alias", "namespace L = legacy::in;", "L"), ("alone", "", "legacy::in")]
    {
        let header = format!(
            "#pragma once\n#include \"dep/d.h\"\n#include \"h.h\"\n{alias}\n\
             template <class T> int t(T x) {{ return {name}::k(x); }}\n"
        );
        let main = "#include \"t.h\"\nint main() { return t(1L); }\n";
        for standard in STANDARDS {
            let at = (&*format!("gate-{tag}"), standard);
            let run = run(at, JUDGED, part, main, &[("t.h", &header)]);
            let stop = get_str(&run.summary, "stop_reason");
            assert_eq!((stop, &*run.patch), (Some("base_verified"), ""), "{tag} {standard}");
            let why = "no reader answers for a name that was written: all that m.cpp reads";
            let kept = "legacy::in::A; legacy::in::f(); legacy::in::g(legacy::in::A)";
            assert_eq!(causes(&run.root, &run.summary), [format!("{why}: {kept}")], "{tag}");
        }
    }
}
