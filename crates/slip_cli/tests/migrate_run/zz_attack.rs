//! Probes of one text with several readers. The value of the program before
//! and after is compared by `migrate_at`; the rest is printed.
use super::wp463_ladders::{report, rows};
use super::wp571_split::migrate_values;
use super::*;

const STR: &str = "#pragma once
int check(const char *text, int value);
#define EXPECT(V) check(#V, V)
";
const LIB: &str = "#include \"t.h\"
int check(const char *text, int value) { return text[0] ? value : -1; }
";

struct Case {
    name: &'static str,
    header: String,
    units: [&'static str; 3],
    /// Whether a published image may edit the macro.
    may_edit: bool,
}

fn go(case: &Case) {
    for standard in ["c++17", "c++20", "c++23"] {
        for mode in ["--judged-control", "--site-ladders"] {
            let tag = format!("zz-{}-{standard}-{}", case.name, &mode[2..]);
            let units = case.units.map(|u| {
                if u.contains("t.h") { u.to_owned() } else { format!("#include \"t.h\"\n{u}") }
            });
            let extra = [
                ("t.h", case.header.as_str()),
                ("lib.cpp", LIB),
                ("b.cpp", &units[1]),
                ("c.cpp", &units[2]),
            ];
            let (run, [before, after]) =
                migrate_values(standard, &tag, &units[0], &extra, "", &[mode], None);
            let judged = rows(report(&run.summary), "blame").len();
            let edited: Vec<_> = run.patch.lines().filter(|l| l.starts_with("+#define")).collect();
            eprintln!(
                "ZZ {tag}: stop={} judged={judged} before={before:?} after={after:?} \
                 patch={} macros={edited:?}",
                run.stop(),
                run.patch.lines().count()
            );
            if std::env::var_os("ZZ_PATCH").is_some() {
                eprintln!("{}", run.patch);
            }
            assert_eq!(before.0, after.0, "{tag}: WRONG VALUE\n{}", run.patch);
            assert!(case.may_edit || edited.is_empty(), "{tag}: {edited:?}");
        }
    }
}

const TWO: &str = "namespace legacy { namespace detail {
inline int Take(int) { return 3; }
inline int Take(long) { return 4; }
} }
#define EXPECT_TAKE(E) EXPECT(legacy::detail::Take(E))
";

/// Only one reader has a better match at the destination, declared after the
/// other expansion of the same reader.
#[test]
fn zz_two_expansions_one_right_one_wrong() {
    go(&Case {
        name: "rightwrong",
        header: format!("{STR}{TWO}"),
        units: [
            "int b(); int c(); int main() { return EXPECT_TAKE(1) * 10 + b() + c(); }\n",
            "int b1() { return EXPECT_TAKE(short(1)); }
namespace acme { namespace detail { inline int Take(short) { return 9; } } }
int b() { return b1() + EXPECT_TAKE(short(1)); }\n",
            "int c() { return EXPECT_TAKE(1L); }\n",
        ],
        may_edit: false,
    });
}

/// The same, but the two overloads return one value of one type.
#[test]
fn zz_better_match_in_unevaluated_and_discarded_code() {
    go(&Case {
        name: "uneval",
        header: format!("{STR}{TWO}"),
        units: [
            "int b(); int c(); int main() { return EXPECT_TAKE(1) * 10 + b() + c(); }\n",
            "namespace acme { namespace detail { inline char Take(short) { return 9; } } }
int b() { return sizeof(EXPECT_TAKE(short(1))) + sizeof(legacy::detail::Take(short(1))); }\n",
            "template <class T> int d() { if constexpr (sizeof(T) == 1) { return EXPECT_TAKE(1L); } return 1; }
int c() { return EXPECT_TAKE(1L) + d<char>() + d<int>(); }\n",
        ],
        may_edit: false,
    });
}

/// A partial specialisation and a primary template for one name.
#[test]
fn zz_specialisation_in_one_reader() {
    go(&Case {
        name: "spec",
        header: format!(
            "{STR}namespace legacy {{ namespace detail {{
template <class T> inline int Take(T) {{ return 3; }}
template <class T> inline int Take(T *) {{ return 4; }}
}} }}
#define EXPECT_TAKE(E) EXPECT(legacy::detail::Take(E))
"
        ),
        units: [
            "int b(); int c(); int main() { return EXPECT_TAKE(1) * 10 + b() + c(); }\n",
            "namespace acme { namespace detail { template <class T> inline int Take(const T *) { return 9; } } }
int b() { const int v = 1; return EXPECT_TAKE(&v); }\n",
            "namespace legacy { namespace detail { template <> inline int Take<char>(char) { return 7; } } }
int c() { return EXPECT_TAKE('a'); }\n",
        ],
        may_edit: false,
    });
}

/// The same without the better match: an explicit specialisation alone.
#[test]
fn zz_explicit_specialisation_only() {
    go(&Case {
        name: "expl",
        header: format!(
            "{STR}namespace legacy {{ namespace detail {{
template <class T> inline int Take(T) {{ return 3; }}
template <class T> inline int Take(T *) {{ return 4; }}
}} }}
#define EXPECT_TAKE(E) EXPECT(legacy::detail::Take(E))
"
        ),
        units: [
            "int b(); int c(); int main() { return EXPECT_TAKE(1) * 10 + b() + c(); }\n",
            "int b() { const int v = 1; return EXPECT_TAKE(&v); }\n",
            "namespace legacy { namespace detail { template <> inline int Take<char>(char) { return 7; } } }
int c() { return EXPECT_TAKE('a'); }\n",
        ],
        may_edit: true,
    });
}

/// One expansion in the argument of the same macro and of another.
#[test]
fn zz_nested_in_an_argument() {
    go(&Case {
        name: "nested",
        header: format!(
            "{STR}{TWO}#define OUTER(E) EXPECT(E + 1)\n#define SECOND(E) EXPECT_TAKE(E)\n"
        ),
        units: [
            "int b(); int c(); int main() { return EXPECT_TAKE(EXPECT_TAKE(1L)) * 10 + b() + c(); }\n",
            "int b() { return OUTER(EXPECT_TAKE(1L)) + OUTER(SECOND(1)); }\n",
            "int c() { return SECOND(OUTER(SECOND(1L))); }\n",
        ],
        may_edit: true,
    });
}

/// The nested form where the inner call finds a better match.
#[test]
fn zz_nested_with_a_better_match() {
    go(&Case {
        name: "nestedwrong",
        header: format!(
            "{STR}{TWO}#define OUTER(E) EXPECT(E + 1)\n#define SECOND(E) EXPECT_TAKE(E)\n"
        ),
        units: [
            "int b(); int c(); int main() { return EXPECT_TAKE(1) * 10 + b() + c(); }\n",
            "namespace acme { namespace detail { inline int Take(short) { return 9; } } }
int b() { return OUTER(SECOND(1)) + OUTER(SECOND(short(1))); }\n",
            "int c() { return SECOND(1L); }\n",
        ],
        may_edit: false,
    });
}

/// The text denotes a class in one reader and a function in another.
#[test]
fn zz_a_class_hides_nothing() {
    go(&Case {
        name: "funcobj",
        header: format!("{STR}{TWO}"),
        units: [
            "int b(); int c(); int main() { return EXPECT_TAKE(1) * 10 + b() + c(); }\n",
            "namespace q { namespace acme { namespace detail { inline int Take(int) { return 9; } } }
int in() { return EXPECT_TAKE(1); } }
int b() { return q::in(); }\n",
            "namespace legacy { namespace q { namespace acme { namespace detail { inline int Take(long) { return 8; } } }
int in() { return EXPECT_TAKE(1L); } } }
int c() { return legacy::q::in(); }\n",
        ],
        may_edit: true,
    });
}

/// A string is used without the call that it shows, in the same reader.
#[test]
fn zz_a_string_of_another_macro() {
    go(&Case {
        name: "string",
        header: format!(
            "{STR}{TWO}#define TEXT(E) check(#E, 2)\n#define SHOW(E) TEXT(legacy::detail::Take(E))\n"
        ),
        units: [
            "int b(); int c(); int main() { return EXPECT_TAKE(1) * 10 + b() + c(); }\n",
            "int b() { return SHOW(1L) + EXPECT_TAKE(1L); }\n",
            "int c() { return EXPECT_TAKE(1L); }\n",
        ],
        may_edit: true,
    });
}

/// A dependent argument beside overloads with a better match only at the
/// instantiation.
#[test]
fn zz_dependent_with_a_better_match() {
    go(&Case {
        name: "dep",
        header: format!("{STR}{TWO}"),
        units: [
            "int b(); int c(); int main() { return EXPECT_TAKE(1) * 10 + b() + c(); }\n",
            "namespace acme { namespace detail { inline int Take(short) { return 9; } } }
template <class T> int d(T v) { return EXPECT_TAKE(v); }
int b() { return d(short(1)) + d(1L); }\n",
            "int c() { return EXPECT_TAKE(1L); }\n",
        ],
        may_edit: false,
    });
}

/// Every reader has the dependent call, and nobody an ordinary one.
#[test]
fn zz_only_dependent_calls() {
    go(&Case {
        name: "onlydep",
        header: format!("{STR}{TWO}"),
        units: [
            "int b(); int c(); template <class T> int d(T v) { return EXPECT_TAKE(v); }
int main() { return d(1) * 10 + b() + c(); }\n",
            "namespace acme { namespace detail { inline int Take(short) { return 9; } } }
template <class T> int e(T v) { return EXPECT_TAKE(v); }
int b() { return e(short(1)) + e(1L); }\n",
            "template <class T> int f(T v) { return EXPECT_TAKE(v); } int c() { return f(1L); }\n",
        ],
        may_edit: false,
    });
}

/// The macro is in a file that no edit may touch.
#[test]
fn zz_a_macro_in_a_read_only_header() {
    for standard in ["c++17", "c++20", "c++23"] {
        for mode in ["--judged-control", "--site-ladders"] {
            let tag = format!("zz-ro-{standard}-{}", &mode[2..]);
            let main = "#include \"t.h\"\n#include \"dep/m.h\"\nint b();
int main() { return EXPECT_TAKE(1) * 10 + b(); }\n";
            let b = "#include \"t.h\"\n#include \"dep/m.h\"\nint b() { return EXPECT_TAKE(1L); }\n";
            let t = format!(
                "{STR}namespace legacy {{ namespace detail {{
inline int Take(int) {{ return 3; }}
inline int Take(long) {{ return 4; }}
}} }}
"
            );
            let extra = [
                ("t.h", t.as_str()),
                ("lib.cpp", LIB),
                ("b.cpp", b),
                ("dep/m.h", "#define EXPECT_TAKE(E) EXPECT(legacy::detail::Take(E))\n"),
            ];
            let (run, [before, after]) =
                migrate_values(standard, &tag, main, &extra, "", &[mode], None);
            eprintln!("ZZ {tag}: stop={} {before:?} {after:?}\n{}", run.stop(), run.patch);
            assert_eq!(before.0, after.0);
            assert!(!run.patch.contains("dep/m.h"), "{}", run.patch);
        }
    }
}

/// The parts of `zz_nested_in_an_argument`, each alone.
#[test]
fn zz_nested_parts() {
    let main = "int b(); int c(); int main() { return EXPECT_TAKE(1) * 10 + b() + c(); }\n";
    let c = "int c() { return EXPECT_TAKE(1L); }\n";
    for (name, b) in [
        ("part-second", "int b() { return SECOND(1L) + SECOND(1); }\n"),
        ("part-outer", "int b() { return OUTER(EXPECT_TAKE(1L)); }\n"),
        ("part-plain", "int b() { return PLAIN(EXPECT_TAKE(1L)) + PLAIN(SECOND(1)); }\n"),
        ("part-self", "int b() { return EXPECT_TAKE(EXPECT_TAKE(1L)); }\n"),
    ] {
        go(&Case {
            name,
            header: format!(
                "{STR}{TWO}#define OUTER(E) EXPECT(E + 1)\n#define PLAIN(E) (E + 1)\n\
                 #define SECOND(E) EXPECT_TAKE(E)\n"
            ),
            units: [main, b, c],
            may_edit: true,
        });
    }
}

/// As `part-outer` and `part-self`, with one overload for every reader, so
/// that no two readers differ.
#[test]
fn zz_nested_one_overload() {
    let main = "int b(); int c(); int main() { return EXPECT_TAKE(1) * 10 + b() + c(); }\n";
    let c = "int c() { return EXPECT_TAKE(2); }\n";
    for (name, b) in [
        ("one-outer", "int b() { return OUTER(EXPECT_TAKE(1)); }\n"),
        ("one-self", "int b() { return EXPECT_TAKE(EXPECT_TAKE(1)); }\n"),
    ] {
        go(&Case {
            name,
            header: format!(
                "{STR}namespace legacy {{ namespace detail {{ inline int Take(int) {{ return 3; }} }} }}\n\
                 #define EXPECT_TAKE(E) EXPECT(legacy::detail::Take(E))\n\
                 #define OUTER(E) EXPECT(E + 1)\n"
            ),
            units: [main, b, c],
            may_edit: true,
        });
    }
}

/// A macro body with two names, each with overloads, in one text.
#[test]
fn zz_two_names_in_one_body() {
    go(&Case {
        name: "twonames",
        header: format!(
            "{STR}{TWO}#define BOTH(A, B) EXPECT(legacy::detail::Take(A) - legacy::detail::Take(B))\n"
        ),
        units: [
            "int b(); int c(); int main() { return BOTH(1L, 1) * 10 + b() + c(); }\n",
            "int b() { return BOTH(1, 1L) + 5; }\n",
            "int c() { return BOTH(1, 1) + BOTH(1L, 1L) + EXPECT_TAKE(1L); }\n",
        ],
        may_edit: true,
    });
}

/// The same with a better match for one of the two names in one reader.
#[test]
fn zz_two_names_one_wrong() {
    go(&Case {
        name: "twonameswrong",
        header: format!(
            "{STR}{TWO}#define BOTH(A, B) EXPECT(legacy::detail::Take(A) - legacy::detail::Take(B))\n"
        ),
        units: [
            "int b(); int c(); int main() { return BOTH(1L, 1) * 10 + b() + c(); }\n",
            "namespace acme { namespace detail { inline int Take(short) { return 9; } } }
int b() { return BOTH(1, short(1)) + 7; }\n",
            "int c() { return BOTH(1, 1) + BOTH(1L, 1L) + EXPECT_TAKE(1L); }\n",
        ],
        may_edit: false,
    });
}

/// The three-file program of the package, left on disk for other compilers.
#[test]
fn zz_three_files_left_on_disk() {
    let header = format!(
        "{STR}namespace legacy {{
template <class T> struct Expected {{ T v; }};
namespace detail {{
template <class T> int TakeExpected(Expected<T> &e) {{ return e.v; }}
template <class T> int TakeExpected(Expected<T> &&e) {{ return e.v + 1; }}
}} }}
#define EXPECT_EXPECTED(E) EXPECT(legacy::detail::TakeExpected(E))
"
    );
    let main = "#include \"t.h\"\n#include <stdio.h>\nint b();
int main() { legacy::Expected<int> e{1}; int v = EXPECT_EXPECTED(e) * 10 + b(); printf(\"%d\\n\", v); return v; }\n";
    let b = "#include \"t.h\"\nint b() { return EXPECT_EXPECTED(legacy::Expected<int>{4}); }\n";
    let extra = [("t.h", header.as_str()), ("lib.cpp", LIB), ("b.cpp", b)];
    let (run, values) =
        migrate_values("c++17", "zz-three", main, &extra, "", &["--judged-control"], None);
    eprintln!("ZZ three stop={} {values:?}\n{}", run.stop(), run.patch);
    if let Some(out) = std::env::var_os("ZZ_OUT") {
        let out = PathBuf::from(out);
        fs::create_dir_all(&out).unwrap();
        for f in ["t.h", "lib.cpp", "b.cpp", "m.cpp"] {
            fs::copy(run.root.join("src").join(f), out.join(f)).unwrap();
        }
        fs::copy(run.root.join("final.patch"), out.join("final.patch")).unwrap();
    }
}

/// Why one header function under an `#if` is refused: no macro, and every
/// reader has one selection of its own.
#[test]
fn zz_header_function_under_an_if() {
    for (name, alt, plain, stringised) in [
        ("hdr", "inline int Take(long) { return 4; }", "inline int Take(int) { return 3; }", false),
        (
            "hdrstr",
            "inline int Take(long) { return 4; }",
            "inline int Take(int) { return 3; }",
            true,
        ),
    ] {
        let text = "legacy::detail::Take(1)";
        let text = if stringised { format!("EXPECT({text})") } else { text.to_owned() };
        let header = format!(
            "{STR}namespace legacy {{ namespace detail {{\n#ifdef ALT\n{alt}\n#else\n{plain}\n#endif\n}} }}\n\
             static int shared() {{ return {text}; }}\n"
        );
        let main = "#include \"t.h\"\nint b(); int main() { return shared() * 10 + b(); }\n";
        let b = "#define ALT\n#include \"t.h\"\nint b() { return shared(); }\n";
        let extra = [("t.h", header.as_str()), ("lib.cpp", LIB), ("b.cpp", b)];
        for mode in ["--judged-control", "--site-ladders"] {
            let (run, values) = migrate_values("c++20", name, main, &extra, "", &[mode], None);
            let c = report(&run.summary).get("judged_control");
            eprintln!(
                "ZZ {name} {mode} stop={} {values:?}\n{}\nUNPUB {:?}\nBLAME {:?}",
                run.stop(),
                run.patch,
                c.and_then(|c| c.get("unpublished")),
                rows(report(&run.summary), "blame")
            );
        }
    }
}

/// Two readers of one macro, each with a header of its own that declares the
/// one overload it calls. The new text is right for both. Fails at 1165b382e:
/// the run publishes only if both units include both headers.
#[test]
fn zz_each_reader_declares_its_own_overload() {
    for standard in ["c++17", "c++20", "c++23"] {
        for mode in ["--judged-control", "--site-ladders"] {
            for (name, both) in [("own", false), ("own-both", true)] {
                let header =
                    format!("{STR}#define EXPECT_TAKE(E) EXPECT(legacy::detail::Take(E))\n");
                let a = "#pragma once
namespace legacy { namespace detail { inline int Take(int) { return 3; } } }\n";
                let b = "#pragma once
namespace legacy { namespace detail { inline int Take(long) { return 4; } } }\n";
                let inc = if both { "#include \"a.h\"\n#include \"b.h\"\n" } else { "" };
                let main = format!(
                    "#include \"t.h\"\n{inc}#include \"a.h\"
int b(); int main() {{ return EXPECT_TAKE(1) * 10 + b(); }}\n"
                );
                let other = format!(
                    "#include \"t.h\"\n{inc}#include \"b.h\"\nint b() {{ return EXPECT_TAKE(1L); }}\n"
                );
                let extra = [
                    ("t.h", header.as_str()),
                    ("a.h", a),
                    ("b.h", b),
                    ("lib.cpp", LIB),
                    ("b.cpp", &other),
                ];
                let tag = format!("zz-{name}-{standard}-{}", &mode[2..]);
                let (run, values) =
                    migrate_values(standard, &tag, &main, &extra, "", &[mode], None);
                let c = report(&run.summary).get("judged_control");
                eprintln!(
                    "ZZ {tag} stop={} {values:?} patch={}\nUNPUB {:?}\nBLAME {:?}",
                    run.stop(),
                    run.patch.lines().count(),
                    c.and_then(|c| c.get("unpublished")),
                    rows(report(&run.summary), "blame").first().and_then(|b| b.get("refutations"))
                );
                assert_eq!(run.stop(), "refusal_free", "{tag}");
            }
        }
    }
}
