//! WP-636. One test file reads a read-only library header that keeps the old
//! namespace, and verify cannot answer for that file. No edit of the owned
//! files is the cause. The program has three such causes, so that it says
//! something of the shape and not of one cause.
use super::one_pass::by_digest;
use super::wp438_judge::{run_configured, run_with_standard};
use super::wp463_ladders::rows;
use super::wp636_stays::{answered, causes, control, same_value};
use super::*;
use std::collections::BTreeSet;

const MAIN: &str = "#include \"a.h\"\n#include \"b.h\"\nint t();
int main() { return legacy::f() + legacy::g() + t(); }\n";
const A_H: &str = "#pragma once\nnamespace legacy { int f(); }\n";
const A: &str = "#include \"a.h\"\nnamespace legacy { int f() { return 3; } }\n";
const B_H: &str = "#pragma once\nnamespace legacy { int g(); }\n";
const B: &str = "#include \"a.h\"\n#include \"b.h\"
namespace legacy { int g() { return f() + 1; } }\n";

/// The include is skipped: the command has `-DLIB_RTTI=0`.
const SKIPPED: &str = "#if LIB_RTTI\n#include <typeinfo>\n#endif\n";
const ARRAY: &str = "inline int cells(int n) { int a[n]; a[0] = n; return a[0]; }\n";
const CLOSURE: &str = "enum Lib { lib_size = sizeof([] { return 1; }) };\n";

struct Then<'a> {
    stop: &'a str,
    /// The cause of each stay.
    stays: &'a [&'a str],
    moves: &'a [&'a str],
}

/// No comparison of compiled code: what verify cannot decide stays undecided.
const RECORDS: &str = "--records-only";

/// `cause` is in the library's header. The test file uses the library and its
/// own function and, if `shared`, a function that the other files have too.
fn check(name: &str, cause: &str, shared: bool, more: &[&str], then: &Then) {
    let lib =
        format!("#pragma once\n{cause}namespace legacy {{ inline int lib() {{ return 5; }} }}\n");
    let (include, value) = if shared { ("#include \"a.h\"\n", "f() - 1") } else { ("", "2") };
    let test = format!(
        "#include \"dep/lib.h\"\n{include}namespace legacy {{ static int q() {{
return lib() + {value}; }} }}\nint t() {{ return legacy::q(); }}\n"
    );
    let files = [
        ("dep/lib.h", &*lib),
        ("a.h", A_H),
        ("a.cpp", A),
        ("b.h", B_H),
        ("b.cpp", B),
        ("t.cpp", &test),
    ];
    for standard in ["c++20", "c++23"] {
        let tag = format!("wp636-library-{name}-{shared}-{standard}{}", more.concat());
        let root = test_root(&tag);
        let options = [&["--judged-control"], more].concat();
        let summary = run_configured(&root, "", MAIN, "", &files, &options, |db| {
            let raw = fs::read_to_string(db).unwrap();
            let flags = format!("\"-std={standard}\", \"-DLIB_RTTI=0\"");
            fs::write(db, raw.replace("\"-std=c++20\"", &flags)).unwrap();
        });
        assert_eq!(causes(&root, &summary), then.stays, "{tag}");
        assert_eq!(get_str(&summary, "stop_reason"), Some(then.stop), "{tag}: {summary:?}");
        let census = get_field(&summary, "stayer_census").unwrap();
        let stay = census.get("rows").and_then(Value::as_array).unwrap();
        let stay: BTreeSet<_> = stay.iter().map(|row| get_str(row, "name").unwrap()).collect();
        let all = BTreeSet::from(["legacy::f()", "legacy::g()", "legacy::q()"]);
        let moves: Vec<_> = all.difference(&stay).copied().collect();
        assert_eq!(moves, then.moves, "{tag}");
        assert_eq!(get_u64(census, "movers"), Some(moves.len() as u64), "{tag}");
        assert_eq!(get_u64(control(&summary), "judgments"), Some(1), "{tag}");
        same_value(standard, &root, &summary, 14);
    }
}

/// A skipped header of the system is no question to a file (WP-242), whether the
/// file uses a function of a shared header or not. So nothing stays for it, and
/// all three functions move.
#[test]
fn wp636_nothing_stays_for_a_skipped_include_of_a_system_header() {
    let _judge = by_digest();
    let then = Then {
        stop: "refusal_free",
        stays: &[],
        moves: &["legacy::f()", "legacy::g()", "legacy::q()"],
    };
    check("skipped", SKIPPED, false, &[], &then);
    check("skipped", SKIPPED, true, &[], &then);
}

/// The header has something without a digest, before the edits as after them.
/// With `--records-only` all that the file reads stays, so its input does
/// not change, and it is `unchanged` (WP-623). What the file does not read is
/// published. Otherwise the compiler decides the file, and all of it moves
/// (WP-794).
#[test]
fn wp636_a_library_without_a_digest_holds_back_only_what_its_reader_reads() {
    let _back_out = back_out::back_out();
    for (name, cause, what) in [
        ("array", ARRAY, "unsupported TypeView/VariableArray"),
        ("closure", CLOSURE, "unsupported local/closure-owner"),
    ] {
        let own = [&*format!("{what}: all that t.cpp reads: legacy::q()")];
        let shared = [&*format!("{what}: all that t.cpp reads: legacy::f(); legacy::q()")];
        let then = |stays, moves| Then { stop: "refusal_free", stays, moves };
        check(name, cause, false, &[RECORDS], &then(&own, &["legacy::f()", "legacy::g()"]));
        check(name, cause, true, &[RECORDS], &then(&shared, &["legacy::g()"]));
        let all = then(&[], &["legacy::f()", "legacy::g()", "legacy::q()"]);
        check(name, cause, false, &[], &all);
        check(name, cause, true, &[], &all);
    }
}

/// The file compares two pairs, and the class stays while its `operator==`
/// moves. A deduction in `<utility>` has no digest in either image, but the
/// difference is what rejects the file. The compiled code names the operator,
/// which stays (WP-799). The other two movers of the file and `h` of the header
/// that it reads move.
#[test]
fn wp636_a_unit_with_a_difference_stays_before_its_file() {
    let _back_out = back_out::back_out();
    let h = "#pragma once\nnamespace legacy { inline int h() { return 1; } }\n";
    let main = "#include <utility>\n#include \"h.h\"
namespace base { struct B { int k = 0; };
inline bool operator==(const B &, const B &) { return true; } }
namespace legacy {
struct Arg : base::B { int v = 0; void print() const; };
inline bool operator==(const Arg &a, const Arg &b) { return a.k == b.k && a.v == b.v; }
void show(const Arg &a) { if (false) a.print(); }
bool right() { Arg a, b; a.v = 1; b.v = 2;
return !(std::make_pair(a, 1) == std::make_pair(b, 1)); }
}
int main() { return legacy::right() ? 6 + legacy::h() : 50; }\n";
    for standard in ["c++20", "c++23"] {
        let root = test_root(&format!("wp636-difference-{standard}"));
        let options = ["--judged-control"];
        let files = [("h.h", h)];
        let summary = run_with_standard(&root, "", main, "", &files, &options, standard);
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
        let [stay] = &causes(&root, &summary)[..] else { panic!("{summary:?}") };
        assert_eq!(stay, "emitted: legacy::operator==(const legacy::Arg &, const legacy::Arg &)");
        let census = get_field(&summary, "stayer_census").unwrap();
        assert_eq!(get_u64(census, "movers"), Some(3));
        same_value(standard, &root, &summary, 7);
    }
}

/// The skipped include names an owned file. What `q()` calls stays, so the file
/// holds no moved name, and the judge would accept an image in which `g` moves. A
/// build with `LIB_OWN` would then return 45 and not 12: `lib` finds the function
/// of the library and not that of `b.h`. Before WP-242 that image was published,
/// a known wrong one. WP-242 cured it: the include refuses the run whatever stays, where
/// a command of the database is left out, which can be that build.
fn a_skipped_include_publishes_nothing(name: &str, include: &str, call: &str, stays: &[&str]) {
    let lib = "#pragma once\nnamespace legacy { inline int g(...) { return 40; } }
#if LIB_OWN\n#include \"../b.h\"\nnamespace legacy { inline int lib() { return g(1) - 2; } }
#else\nnamespace legacy { inline int lib() { return 5; } }\n#endif\n";
    let test = format!(
        "#include \"dep/lib.h\"\n{include}namespace legacy {{ static int q() {{ return {call}; }} }}
int t() {{ return legacy::q(); }}\n"
    );
    let files = [
        ("dep/lib.h", lib),
        ("a.h", "#pragma once\nnamespace legacy { int f(); }\n"),
        ("a.cpp", "#include \"a.h\"\nnamespace legacy { int f() { return 0; } }\n"),
        ("b.h", "#pragma once\nnamespace legacy { int g(int); }\n"),
        ("b.cpp", "#include \"b.h\"\nnamespace legacy { int g(int) { return 7; } }\n"),
        ("t.cpp", &test),
    ];
    let main = "#include \"b.h\"\nint t();\nint main() { return legacy::g(1) + t(); }\n";
    for standard in ["c++20", "c++23"] {
        let root = test_root(&format!("wp636-library-{name}-{standard}"));
        let options = ["--judged-control", "--allow-not-compiled=cl"];
        let summary = run_configured(&root, "", main, "", &files, &options, |db| {
            let raw = fs::read_to_string(db).unwrap();
            let flags = format!("\"-std={standard}\", \"-DLIB_OWN=0\"");
            let raw = raw.replace("\"-std=c++20\"", &flags);
            // Slip does not read this command, so the run does not see every build.
            let src = root.join("src").display().to_string();
            let left_out = format!(
                ",{{\"directory\":\"{src}\",\"file\":\"left.cpp\",\
                 \"arguments\":[\"cl\",\"/c\",\"left.cpp\"]}}]\n"
            );
            let raw = raw.trim_end().strip_suffix(']').unwrap().to_owned();
            fs::write(db, raw + &left_out).unwrap();
        });
        let first = ["t.cpp: unverified: Indeterminate"];
        answered(&root, &summary, &first, "gate_rejected", stays);
        let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
        assert_eq!(patch, "", "{name} {standard}: published");
        assert_eq!(rows(&summary, "changed_files").len(), 0, "{name} {standard}: {summary:?}");
        same_value(standard, &root, &summary, 12);
    }
}

#[test]
fn wp636_a_skipped_include_of_an_owned_file_publishes_nothing() {
    let _back_out = back_out::back_out();
    let stays = ["unverified: Indeterminate: all of t.cpp: legacy::q()"];
    a_skipped_include_publishes_nothing("owned", "", "lib()", &stays);
}

/// The file also calls a function of a shared header, which stays too.
#[test]
fn wp636_a_skipped_include_beside_a_shared_header_publishes_nothing() {
    let _back_out = back_out::back_out();
    let stays = [
        "unverified: Indeterminate: all of t.cpp: legacy::q()",
        "unverified: Indeterminate: all that t.cpp reads: legacy::f()",
    ];
    a_skipped_include_publishes_nothing(
        "owned-shared",
        "#include \"a.h\"\n",
        "lib() + f()",
        &stays,
    );
}

const STREAM_H: &str = "#ifndef DEP_D_H
#define DEP_D_H
#include <type_traits>
#include <utility>
namespace legacy {
struct raw_stream { int n = 0; };
inline raw_stream &operator<<(raw_stream &s, int v) { s.n += v; return s; }
template <typename S, typename T>
std::enable_if_t<!std::is_reference_v<S> && std::is_base_of_v<raw_stream, S>, S &&> operator<<(S &&s, const T &v) {
  s << v;
  return std::move(s);
}
}
#endif
";
/// A printer of another library, which looks for the stream's operator and
/// takes the other branch if it is not viable.
const KIT_H: &str = "#pragma once
#include <utility>
namespace kit {
struct sink { int n = 0; };
struct blocker {};
void operator<<(blocker, blocker);
template <class T, class E = void> struct stream_switch {
  static const T &printable(const T &v) { return v; }
};
template <class T> decltype(auto) printable(const T &v) { return stream_switch<T>::printable(v); }
struct stream_printer {
  template <class T> static auto print(const T &v, sink *s) -> decltype((void)(*s << kit::printable(v))) { *s << kit::printable(v); }
};
struct fallback_printer {
  template <class T> static void print(const T &, sink *s) { s->n += 40; }
};
template <class T, class E, class P, class... Ps> struct find_first : find_first<T, E, Ps...> {};
template <class T, class P, class... Ps>
struct find_first<T, decltype(P::print(std::declval<const T &>(), nullptr)), P, Ps...> { using type = P; };
template <class T> int show(const T &v) {
  sink s;
  find_first<T, void, stream_printer, fallback_printer>::type::print(v, &s);
  return s.n;
}
}
";

const INFO_H: &str = "#pragma once\nnamespace legacy {\nstruct Info {\n  int v;\n};\n}\n";

/// What the printer tries first differs, and a deduction has no digest in
/// either image. The file's own function stays, which cures neither. Then all
/// that the file reads stays, and the file that is independent of it moves. This is
/// by the records alone: the comparison finds the same code, and `Info` moves too
/// (`skipped_includes.rs`).
#[test]
fn wp636_all_that_a_file_reads_stays_last_when_it_has_a_difference() {
    let _back_out = back_out::back_out();
    let main = "#include \"dep/d.h\"\n#include \"dep/kit.h\"\n#include \"a.h\"
namespace legacy { static int q() { return kit::show(Info{3}); } }
int main() { return legacy::q(); }\n";
    let other = "namespace legacy { int z() { return 1; } }\n";
    let files = [("dep/d.h", STREAM_H), ("dep/kit.h", KIT_H), ("a.h", INFO_H), ("z.cpp", other)];
    for standard in ["c++17", "c++20", "c++23"] {
        let root = test_root(&format!("wp636-difference-last-{standard}"));
        let options = ["--judged-control", RECORDS];
        let summary = run_with_standard(&root, "", main, "", &files, &options, standard);
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
        let stays = [
            "finding: DerivedChanged: all of m.cpp: legacy::q()",
            "finding: DerivedChanged: all that m.cpp reads: legacy::Info",
        ];
        assert_eq!(causes(&root, &summary), stays);
        let census = get_field(&summary, "stayer_census").unwrap();
        assert_eq!(get_u64(census, "movers"), Some(1));
        same_value(standard, &root, &summary, 40);
    }
}

/// The same two causes in a file that has no moving declaration of its own.
/// All that it reads stays at once, a class that has no part in it too. A
/// class that only another file reads moves.
#[test]
fn wp636_a_class_that_the_rejected_file_does_not_read_moves() {
    let _back_out = back_out::back_out();
    let main = "#include \"dep/d.h\"\n#include \"dep/kit.h\"\n#include \"a.h\"\n#include \"b.h\"
int main() { return kit::show(legacy::Info{3}) + legacy::Other{2}.w; }\n";
    let files = [
        ("dep/d.h", STREAM_H),
        ("dep/kit.h", KIT_H),
        ("a.h", INFO_H),
        ("b.h", "#pragma once\nnamespace legacy {\nstruct Other {\n  int w;\n};\n}\n"),
        ("c.h", "#pragma once\nnamespace legacy {\nstruct Third {\n  int t;\n};\n}\n"),
        ("b.cpp", "#include \"c.h\"\nint other() { return legacy::Third{2}.t; }\n"),
    ];
    for standard in ["c++17", "c++20", "c++23"] {
        let root = test_root(&format!("wp636-class-not-read-{standard}"));
        let options = ["--judged-control", RECORDS];
        let summary = run_with_standard(&root, "", main, "", &files, &options, standard);
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
        let cause = "finding: DerivedChanged: all that m.cpp reads: ";
        let stays = causes(&root, &summary);
        assert_eq!(stays, [format!("{cause}legacy::Info; legacy::Other")]);
        let census = get_field(&summary, "stayer_census").unwrap();
        assert_eq!(get_u64(census, "movers"), Some(1));
        same_value(standard, &root, &summary, 42);
    }
}
