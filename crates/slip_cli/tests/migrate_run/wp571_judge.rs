//! WP-571. Which images a run with site ladders publishes, and which stale
//! rows can stop one (`spec/landed/migrate/WP-477.md`). A program is C++20
//! where its test names no other standard.
use super::wp438_judge::run_configured;
use super::wp463_ladders::rows;
use super::wp571_split::{LADDERS, OPEN, USER, WRAP, migrate, migrate_at, migrate_flags};
use super::wp636_stays::same_value;
use super::*;

/// `f` is declared and defined by one macro, in openings only the first of
/// which an edit reaches.
const BOTH: &str = "#define BOTH(N) OPEN { void f(); } namespace N { void f() {} }\nBOTH(legacy)\n";

/// The repair pins `hv`, and the next image moves its caller. There `look`
/// finds the generic overload only. Every reader parses, but the row that says
/// so rejects the one that instantiates `look` (WP-609). The judge keeps `N`
/// where `hv` is, or lets both spell the other side, and the image is right.
#[test]
fn wp571_a_pinned_split_must_not_change_an_instantiation() {
    let types = "namespace legacy { struct N { int n; }; template<class T> int hv(T) { return 9; } \
                 template<class T> int look(T t) { return hv(t); } }\n";
    let both = "#define BOTH(M) OPEN { int hv(N); } namespace M { int hv(N a) { return a.n; } }\n";
    let main = format!(
        "{OPEN}{types}{both}BOTH(legacy)\nint main() {{ return legacy::look(legacy::N{{3}}) - 3; }}\n"
    );
    // The same with the caller in a file of its own.
    let other = format!("{OPEN}{both}#include \"n.h\"\nBOTH(legacy)\nint main() {{ return 0; }}\n");
    let caller = "#include \"n.h\"\nnamespace legacy { int hv(N); }\n\
                  int go() { return legacy::look(legacy::N{3}); }\n";
    let extra = [("b.cpp", caller), ("n.h", types)];
    let passes: &[&str] = &["--site-ladders", "--passes", "2"];
    let kept = "acme::look(legacy::N{3})";
    for (name, main, extra, options, call) in [
        ("one", &main, &[][..], LADDERS, kept),
        ("passes", &main, &[][..], passes, kept),
        ("two", &other, &extra[..], LADDERS, "acme::look(acme::N{3})"),
    ] {
        // `migrate` compares what the sources and the image return.
        let run = migrate(&format!("wp571-pinned-{name}"), main, extra, "", options, None);
        assert_eq!(run.stop(), "refusal_free", "{name}: {:?}", run.summary);
        assert!(run.patch.contains(call), "{name}: {}", run.patch);
        let import = run.patch.contains("namespace acme { using ::legacy::hv; }");
        assert_eq!(import, name == "two", "{name}: {}", run.patch);
        let [(entity, Some(_))] = run.splits("direct")[..] else { panic!("{:?}", run.summary) };
        assert!(entity.starts_with("legacy::hv("), "{name}: {entity}");
    }
    // The ordinary plan keeps `N` with its overload, and no image splits it.
    let run = migrate("wp571-pinned-ordinary", &main, &[], "", &[], None);
    assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
    assert!(run.patch.contains("acme::look(legacy::N{3})"), "{}", run.patch);
    assert!(rows(&run.summary, "refutations").is_empty(), "{:?}", run.summary);
}

/// `hv(N)` stays in every program, `N` and `look` can move, and `look` would
/// then call the generic overload: 9 instead of 3. What holds `hv` differs,
/// and in most of them no image splits an entity. The changed row of the
/// instantiation always rejects its reader (WP-609). Then `N` stays as well
/// and the rest is published. With C linkage and two passes nothing is. With one
/// pass `hv` stays before the first image (WP-726), and the rest is published.
#[test]
fn wp571_an_overload_that_stays_must_not_change_a_call() {
    let types = "namespace legacy { struct N { int n; }; template<class T> int hv(T) { return 9; } \
                 template<class T> int look(T t) { return hv(t); } }\n";
    let header = format!("#pragma once\n{types}");
    let include = "#include \"n.h\"\n";
    let main = "int main() { return legacy::look(legacy::N{3}); }\n";
    let go = "int go();\nint main() { return go(); }\n";
    let caller = "int go() { return legacy::look(legacy::N{3}); }\n";
    let define = "#define DEF(M) namespace M { int hv(N a) { return a.n; } }\nDEF(legacy)\n";
    // Planning keeps `hv` before any edit, since its body is stringized.
    let planned = format!(
        "{OPEN}{WRAP}{types}#define BOTH OPEN {{ int hv(N); }} \
         WRAP(namespace legacy {{ int hv(N a) {{ return a.n; }} }})\nBOTH\n"
    );
    // Alone, the first image splits this `f`.
    let also = BOTH.replace("BOTH", "ALSO");
    // `m.cpp` moves its declaration and keeps its definition. `b.cpp`
    // declares the name that stays. Only C++ linkage makes that a split.
    let split = |linkage: &str| {
        let main = format!(
            "{OPEN}{include}#define BOTH(M) OPEN {{ {linkage} int hv(N); }} \
             namespace M {{ {linkage} int hv(N a) {{ return a.n; }} }}\nBOTH(legacy)\n{go}"
        );
        let caller = format!(
            "{OPEN}{include}#define ID(M) OPEN {{ {linkage} int id(); }} \
             namespace M {{ {linkage} int hv(N); {linkage} int id() {{ return 1; }} }}\n\
             ID(legacy)\n{caller}"
        );
        (main, vec![("b.cpp", caller), ("n.h", header.clone())])
    };
    let (c_main, c_extra) = split("extern \"C\"");
    let (cxx_main, cxx_extra) = split("");
    let declared = format!("{header}namespace legacy {{ int hv(N); }}\n");
    let third = [("b.cpp", caller), ("c.cpp", define)];
    let third = third.map(|(path, text)| (path, format!("{include}{text}")));
    let third: Vec<_> = third.into_iter().chain([("n.h", declared)]).collect();
    // The image has an import for the call in `USE`.
    let alias = "namespace legacy { inline int Name() { return 0; } }\n\
                 #define USE(acme) legacy::Name\nint item = USE(x)();\n";
    let programs = [
        ("planned", format!("{planned}{main}"), vec![], false),
        ("planned-beside-both", format!("{planned}{also}{main}"), vec![], false),
        ("c-linkage", c_main, c_extra, false),
        ("cxx-linkage", cxx_main, cxx_extra, true),
        ("argument", format!("{types}{define}{main}"), vec![], false),
        (
            "argument-declared",
            format!("{types}namespace legacy {{ int hv(N); }}\n{define}{main}"),
            vec![],
            false,
        ),
        ("argument-third-file", format!("{include}{go}"), third, false),
        ("argument-and-an-alias", format!("{alias}{types}{define}{main}"), vec![], false),
    ];
    for (name, main, extra, splits) in programs {
        let extra: Vec<_> = extra.iter().map(|(path, text)| (*path, text.as_str())).collect();
        for (mode, options) in [("one", LADDERS), ("two", &["--site-ladders", "--passes", "2"])] {
            let tag = format!("wp571-stays-{name}-{mode}");
            let run = migrate(&tag, &main, &extra, "", options, None);
            assert_eq!(run.code, 3, "{tag}");
            if name == "c-linkage" && mode == "two" {
                assert_eq!(run.stop(), "base_verified", "{tag}: {:?}", run.summary);
                assert!(run.patch.is_empty(), "{tag}: {}", run.patch);
            } else {
                assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
                assert!(run.patch.contains("acme::look(legacy::N{3})"), "{tag}: {}", run.patch);
            }
            if name == "c-linkage" {
                same_value("c++20", &run.root, &run.summary, 3);
            }
            let issues = rows(&run.summary, "refutations");
            let found: Vec<_> = issues
                .iter()
                .map(|r| (get_str(r, "cause").unwrap(), get_str(r, "name").unwrap()))
                .collect();
            let expected: &[_] = match (splits, mode) {
                // `hv` stays before the first judgment (WP-726). The two
                // openings of `id` are in one invocation, and only a judgment
                // finds that one of them is not written.
                (true, "one") => &[("split", "legacy::id()")],
                (true, _) => &[("split", "acme::hv(acme::N)"), ("split", "legacy::id()")],
                (false, _) => &[],
            };
            assert_eq!(found, expected, "{tag}: {:?}", run.summary);
        }
    }
}

/// A policy keeps `k`, and with it the linkage block it shares with an
/// overload of `operator+`. The parameter type and the calling template can
/// move, and `add` would then call the generic overload: 1 instead of 4. That
/// changed row rejects the reader (WP-609), which stays, and `f` moves.
/// Without the stay the whole program moves.
#[test]
fn wp571_an_overload_beside_a_policy_stay_must_not_change_a_call() {
    let types = "namespace legacy { struct T { int q; }; \
                 template<class X> int operator+(X, long) { return 1; } \
                 template<class X> int add(X x) { return x + 0; } }\n";
    let block = "namespace legacy {\nextern \"C++\" {\ninline int k() { return 0; }\n\
                 inline int operator+(T, int) { return 4; }\n}\n}\n";
    let main = "namespace legacy { int f() { return 0; } }\nint g();\nint main() { return g(); }\n";
    let caller = "int g() { return legacy::add(legacy::T{0}); }\n";
    let one = [("b.cpp", format!("{types}{block}{caller}"))];
    let header = [
        ("b.cpp", format!("#include \"h.h\"\n{caller}")),
        ("h.h", format!("#pragma once\n{types}{block}")),
    ];
    let stay = "stay legacy::k\n";
    for (name, extra) in [("file", &one[..]), ("header", &header[..])] {
        let extra: Vec<_> = extra.iter().map(|(path, text)| (*path, text.as_str())).collect();
        // `migrate` compares what the sources and the image return.
        for (mode, policy, options) in [
            ("one", stay, LADDERS),
            ("two", stay, &["--site-ladders", "--passes", "2"]),
            ("ordinary", stay, &[]),
            ("ordinary-free", "", &[]),
            ("free", "", LADDERS),
        ] {
            let tag = format!("wp571-policy-{name}-{mode}");
            let run = migrate(&tag, main, &extra, policy, options, None);
            assert_eq!((run.stop(), run.code), ("refusal_free", 4), "{tag}: {:?}", run.summary);
            assert!(run.patch.contains("+namespace acme { int f()"), "{tag}: {}", run.patch);
            let moved = run.patch.contains("acme::add(acme::T{0})");
            assert_eq!(moved, policy.is_empty(), "{tag}: {}", run.patch);
        }
    }
}

/// The first image moves the declaration and leaves the definition. Verify
/// accepts both of its readers, since no file has a declaration of each
/// side, so only the split refutes it. The two rules need each other. With one
/// pass that image is not judged: `f` stays before it (WP-726).
#[test]
fn wp571_a_split_that_every_reader_accepts() {
    let main =
        format!("{OPEN}#define BOTH(N) OPEN {{ }} namespace N {{ void f() {{}} }}\nBOTH(legacy)\n");
    for (name, options) in [("one", LADDERS), ("two", &["--site-ladders", "--passes", "2"])] {
        let tag = format!("wp571-accepted-split-{name}");
        // The image is linked. That of the split is not a program.
        let run = migrate(&tag, &main, &[("b.cpp", USER)], "", options, None);
        assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
        assert!(run.patch.contains("+#define OPEN namespace acme"), "{tag}: {}", run.patch);
        assert!(!run.patch.contains("BOTH(acme)"), "{tag}: {}", run.patch);
        assert!(run.side("movers").is_empty(), "{tag}: {:?}", run.summary);
        if name == "one" {
            assert!(rows(&run.summary, "refutations").is_empty(), "{tag}: {:?}", run.summary);
            continue;
        }
        let [("acme::f()", Some(_))] = run.splits("kept_via")[..] else {
            panic!("{tag}: {:?}", run.summary)
        };
        // Nothing else spoke against that image.
        assert_eq!(rows(&run.summary, "refutations").len(), 1, "{tag}: {:?}", run.summary);
        let ladders = get_field(&rows(&run.summary, "rounds")[0], "site_ladders").unwrap();
        let [split, repaired] = rows(ladders, "blame") else { panic!("{tag}: {ladders:?}") };
        let [only] = rows(split, "refutations") else { panic!("{tag}: {split:?}") };
        assert_eq!(get_str(only, "reason"), Some("split"), "{tag}");
        assert!(rows(split, "newly_rejected").is_empty(), "{tag}: {split:?}");
        assert!(rows(repaired, "refutations").is_empty(), "{tag}: {repaired:?}");
    }
}

/// Verify accepts the reader of `b.cpp` by outcome: only one part of its
/// directive pair can name both namespaces (WP-492). That is enough
/// to publish.
#[test]
fn wp571_a_reader_accepted_by_outcome_still_publishes() {
    let main = format!("{OPEN}{BOTH}int go();\nint main() {{ legacy::f(); return go() - 3; }}\n");
    let keep = "namespace legacy { inline int stays() { return 0; } namespace sub { \
                struct Delta { int v; }; struct Big { int v; operator Delta() const; }; \
                inline int x() { return 0; } } }\n";
    let other = "#include \"dep/keep.h\"\nnamespace legacy { int moves() { return 1; } }\n\
                 namespace legacy { namespace sub { int y() { return 2; } } }\n\
                 using namespace legacy;\nusing namespace sub;\n\
                 sub::Big::operator Delta() const { return Delta{v}; }\n\
                 int go() { return moves() + x() + y(); }\n";
    let extra = [("b.cpp", other), ("dep/keep.h", keep)];
    let run = migrate("wp571-by-outcome", &main, &extra, "", LADDERS, None);
    assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
    assert!(run.patch.contains("+namespace acme { int moves()"), "{}", run.patch);
    assert!(run.patch.contains("\n using namespace legacy;"), "{}", run.patch);
    let [("legacy::f()", Some(_))] = run.splits("direct")[..] else { panic!("{:?}", run.summary) };
}

/// What a run does today, not what it should do: one name verify has no
/// verdict on holds back the whole image. `b.cpp` reads nothing that moves,
/// and the image is right, as ordinary mode shows. The front end does not keep
/// the qualifier of `i.I::~I()` for an `int`
/// (`unaccounted spelling/pseudo-destructor-qualifier`). Without the qualifier
/// the same program is published, and so it is with `p->Q::~Q()`, whose
/// qualifier verify reads since WP-923. Nor does verify account for the call of a
/// closure in a `static_assert`.
#[test]
fn wp571_a_reader_of_no_mover_can_hold_back_the_image() {
    let main = "namespace legacy { int moves() { return 5; } }\n\
                int main() { return legacy::moves(); }\n";
    let other = "#include \"dep/q.h\"\nint other() { Q q; return gone(&q); }\n";
    let header = |call: &str, rest: &str| {
        format!(
            "#pragma once\nstruct Q {{ int v = 1; }};\ntypedef int I;\n\
             template <class T> int gone(T *p) {{ int i = 0; return ({call}, (void)p, i + 7); }}\n{rest}"
        )
    };
    for (name, written, rest, published) in [
        ("undecided", "p->~T()", "static_assert([] { return 4; }() == 4);\n", false),
        ("scalar", "i.I::~I()", "", false),
        ("qualified", "p->Q::~Q()", "", true),
        ("unqualified", "p->~T()", "", true),
    ] {
        let tag = format!("wp571-no-mover-{name}");
        let header = header(written, rest);
        let extra = [("b.cpp", other), ("dep/q.h", header.as_str())];
        for (mode, options) in [("ladders", LADDERS), ("ordinary", &[])] {
            let tag = format!("{tag}-{mode}");
            let run = migrate(&tag, main, &extra, "", options, None);
            assert_eq!(run.code, 5, "{tag}");
            let last = rows(&run.summary, "rounds").last().unwrap();
            let gate = get_field(last, "publication").unwrap();
            let unverified = u64::from(!published);
            assert_eq!(get_u64(gate, "unverified"), Some(unverified), "{tag}: {gate:?}");
            if options.is_empty() || published {
                assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
                assert!(
                    run.patch.contains("+namespace acme { int moves()"),
                    "{tag}: {}",
                    run.patch
                );
            } else {
                run.withheld(&tag);
            }
        }
    }
}

/// `m.cpp` has the only declaration that moves, and the image is right.
const MOVES: &str = "namespace legacy { int moves() { return 5; } }\n\
                     int main() { return legacy::moves(); }\n";

/// Migrates [`MOVES`] beside `b.cpp`, which reads nothing that moves.
/// Ordinary mode publishes the right image. With ladders it is held back
/// for `b.cpp` in the `held` standards. Every unit also has `flags`.
fn a_file_beside_the_mover(name: &str, other: &str, flags: &[&str], standards: &[(&str, bool)]) {
    for &(standard, held) in standards {
        let standard_flag = format!("-std={standard}");
        let flags = [&[standard_flag.as_str()], flags].concat();
        for (mode, options) in [("ladders", LADDERS), ("ordinary", &[])] {
            let tag = format!("wp571-{name}-{standard}-{mode}");
            let run = migrate_flags(&flags, &tag, MOVES, &[("b.cpp", other)], "", options);
            // Both programs, from the sources and from what is published.
            assert_eq!(run.code, 5, "{tag}");
            if held && mode == "ladders" {
                run.withheld(&tag);
                assert_eq!(run.held_back_by(), ["b.cpp"], "{tag}");
            } else {
                assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
                assert!(run.patch.contains("+namespace acme { int moves()"), "{tag}");
                assert!(get_field(&run.summary, "not_accepted").is_none(), "{tag}");
            }
        }
    }
}

/// Verify compares a `using enum` in a function template since WP-620, so a
/// file with one no longer holds back the image. `<compare>` has one.
#[test]
fn wp571_a_using_enum_in_a_template_beside_the_mover_is_published() {
    let other = "enum class E { a, b };\n\
                 template <class T> int item(T) { using enum E; return int(a); }\n";
    a_file_beside_the_mover("using-enum", other, &[], &[("c++20", false), ("c++23", false)]);
}

/// What a run does today, not what it should do. Verify has no account of a
/// lambda in a `static_assert` at namespace scope (`unsupported
/// local/closure-owner`), at C++17 already. The row is equal before and after,
/// `b.cpp` has no edit, and the whole image is withheld. WP-643 is to let
/// verify read the unit; WP-616 is to stop a row that is equal before and
/// after from withholding a run.
#[test]
fn wp571_a_lambda_in_a_static_assert_holds_back_the_image() {
    let other = "static_assert([] { return 4; }() == 4);\n";
    let standards = [("c++17", true), ("c++20", true), ("c++23", true)];
    a_file_beside_the_mover("static-assert", other, &[], &standards);
}

/// What a run does today, not what it should do: from C++20 on a file that
/// includes `<vector>` of libstdc++ holds back every image, also since WP-620.
/// Substitution records are left that verify cannot resolve, and WP-619, after
/// WP-631, is to treat them.
#[test]
fn wp571_a_standard_header_holds_back_the_image() {
    let other = "#include <vector>\nint other() { return 1; }\n";
    let standards = [("c++17", false), ("c++20", true), ("c++23", true)];
    a_file_beside_the_mover("vector", other, &[], &standards);
}

/// What a run does today, not what it should do: with libc++ `<vector>`
/// holds back every image at C++17 already. Verify has no account of the
/// flags of an attribute on four of its functions, such as `__do_strtod`
/// (`unaccounted AttrNode/flags`), and leaves substitution records open as
/// with libstdc++ (WP-619).
#[test]
fn wp571_a_libcxx_header_holds_back_the_image_at_cxx17() {
    if !Path::new("/usr/include/c++/v1/vector").exists() {
        let required = std::env::var_os("SLIP_REQUIRE_ALL").is_some_and(|v| v == "1");
        assert!(!required, "no libc++ headers in /usr/include/c++/v1 (SLIP_REQUIRE_ALL=1)");
        eprintln!("SKIP wp571_a_libcxx_header: no libc++ headers in /usr/include/c++/v1");
        return;
    }
    let other = "#include <vector>\nint other() { return 1; }\n";
    a_file_beside_the_mover("libcxx-vector", other, &["-stdlib=libc++"], &[("c++17", true)]);
}

/// The list has every reader verify does not accept and no other, by main
/// file and not in the order of the compilation database. `state` is
/// verify's state of the reader (`spec/verify.md` §7), not its tier.
#[test]
fn wp571_a_withheld_run_names_its_readers() {
    let held = "static_assert([] { return 4; }() == 4);\n";
    let extra = [("d.cpp", held), ("a.cpp", "int third() { return 1; }\n"), ("b.cpp", held)];
    let run = migrate("wp571-names", MOVES, &extra, "", LADDERS, None);
    run.withheld("names");
    assert_eq!(run.held_back_by(), ["b.cpp", "d.cpp"]);
    for reader in rows(get_field(&run.summary, "not_accepted").unwrap(), "readers") {
        assert_eq!(get_str(reader, "state"), Some("mismatch"), "{reader:?}");
        let reason = get_field(reader, "reason").unwrap();
        // Their undecided rows are equal, so the comparison is asked, and it
        // has nothing to compare.
        assert_eq!(get_str(reason, "reason"), Some("undecided"), "{reader:?}");
        let detail = "it reads no file that the image changes";
        assert_eq!(get_str(reason, "detail"), Some(detail), "{reader:?}");
    }
}

/// The two halves of a function with C language linkage are one entity
/// ([dcl.link]/6), so parting them is no split. Here every call names the
/// function and the image is the same program. A call by argument-dependent
/// lookup can change: `wp571_an_overload_that_stays_must_not_change_a_call`.
#[test]
fn wp571_a_c_linkage_function_may_split() {
    let both = "#define BOTH(N) OPEN { extern \"C\" int f(); } \
                namespace N { extern \"C\" int f() { return 3; } }\nBOTH(legacy)\n";
    let main = format!("{OPEN}{both}");
    let user =
        "namespace legacy { extern \"C\" int f(); }\nint main() { return legacy::f() - 3; }\n";
    let run = migrate("wp571-c-linkage", &main, &[("b.cpp", user)], "", LADDERS, None);
    assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
    assert!(run.patch.contains("+#define OPEN namespace acme"), "{}", run.patch);
    assert!(run.patch.contains("\n BOTH(legacy)"), "{}", run.patch);
    assert!(run.patch.contains("acme::f()"), "{}", run.patch);
    assert!(rows(&run.summary, "refutations").is_empty(), "{:?}", run.summary);
}

/// What a run does today, not what it should do: WP-622 is to treat this.
/// The halves of an `inline` or `constexpr` function with C language linkage
/// are parted like those of any other. Verify accepts every reader, and
/// Clang builds the image to the same value. GCC 14 does not build these
/// two. It says `inline function 'int acme::hv(acme::N)' used but never
/// defined`, and the link or the constant expression fails. GCC can also
/// build such an image, to a program that returns another value:
/// [`wp571_known_wrong_a_constexpr_c_linkage_split_changes_an_overload`].
#[test]
fn wp571_an_inline_c_linkage_function_still_splits() {
    let types = |kind: &str| {
        format!(
            "namespace legacy {{ struct N {{ int n; }}; \
             template<class T> {kind} int hv(T) {{ return 9; }} \
             template<class T> {kind} int look(T t) {{ return hv(t); }} }}\n"
        )
    };
    let both = |kind: &str| {
        format!(
            "{OPEN}#define BOTH(M) OPEN {{ extern \"C\" {kind} int hv(N); }} \
             namespace M {{ extern \"C\" {kind} int hv(N a) {{ return a.n; }} }}\nBOTH(legacy)\n"
        )
    };
    let constant = format!(
        "{}{}int a[legacy::look(legacy::N{{3}})];\nint main() {{ return sizeof(a) / sizeof(int); }}\n",
        types("constexpr"),
        both("constexpr")
    );
    let main = "#include \"n.h\"\nint go();\nint main() { return go(); }\n";
    let header = format!("#pragma once\n{}{}", types("inline"), both("inline"));
    let caller = "#include \"n.h\"\nint go() { return legacy::look(legacy::N{3}); }\n";
    let extra = [("b.cpp", caller), ("n.h", header.as_str())];
    for (name, main, extra) in [("constexpr", constant.as_str(), &[][..]), ("inline", main, &extra)]
    {
        let run = migrate(&format!("wp571-c-{name}"), main, extra, "", LADDERS, None);
        assert_eq!((run.stop(), run.code), ("refusal_free", 3), "{name}: {:?}", run.summary);
        assert!(run.patch.contains("+#define OPEN namespace acme"), "{name}: {}", run.patch);
        assert!(run.patch.contains("\n BOTH(legacy)"), "{name}: {}", run.patch);
        assert!(rows(&run.summary, "refutations").is_empty(), "{name}: {:?}", run.summary);
        let last = rows(&run.summary, "rounds").last().unwrap();
        let gate = get_field(last, "publication").unwrap();
        assert_eq!(get_u64(gate, "unverified"), Some(0), "{name}: {gate:?}");
    }
}

/// KNOWN WRONG, and WP-622 is to treat it: with ladders a run publishes an
/// image that GCC builds to another value. `hv(N)` is one entity with C
/// language linkage, its declaration moves and its `constexpr` definition
/// stays. Clang takes the definition for the call in `look`, and the program
/// returns 1 as before. GCC 14 finds none for `acme::hv`, so the call is no
/// constant expression. In a template argument that is a substitution
/// failure and no error: the other `pick` is chosen and the program returns
/// 2. Verify accepts every reader. The image of ordinary mode is right: both
/// halves stay, and both compilers return 1.
#[test]
fn wp571_known_wrong_a_constexpr_c_linkage_split_changes_an_overload() {
    let main = format!(
        "{OPEN}namespace legacy {{ struct N {{ int n; }}; \
         template<class T> constexpr int hv(T) {{ return 9; }} \
         template<class T> constexpr int look(T t) {{ return hv(t); }} }}\n\
         #define BOTH(M) OPEN {{ extern \"C\" constexpr int hv(N); }} \
         namespace M {{ extern \"C\" constexpr int hv(N a) {{ return a.n; }} }}\n\
         BOTH(legacy)\n\
         template<class T, int V = legacy::look(T{{3}})> int pick(int) {{ return 1; }}\n\
         template<class T> int pick(...) {{ return 2; }}\n\
         int main() {{ return pick<legacy::N>(0); }}\n"
    );
    let gcc = oracle::find_subject(&["g++", "g++-14"]);
    if gcc.is_none() {
        eprintln!("SKIP wp571_known_wrong GCC half: no g++ on PATH");
    }
    for standard in ["c++17", "c++20", "c++23"] {
        for (mode, options, published) in [("ordinary", &[][..], 1), ("ladders", LADDERS, 2)] {
            let tag = format!("wp571-constexpr-overload-{standard}-{mode}");
            // Clang's programs of the sources and of the image return the same.
            let run = migrate_at(standard, &tag, &main, &[], "", options, None);
            assert_eq!((run.stop(), run.code), ("refusal_free", 1), "{tag}: {:?}", run.summary);
            let split = run.patch.contains("+#define OPEN namespace acme")
                && run.patch.contains("\n BOTH(legacy)");
            assert_eq!(split, mode == "ladders", "{tag}: {}", run.patch);
            assert!(rows(&run.summary, "refutations").is_empty(), "{tag}: {:?}", run.summary);
            if split {
                let last = rows(&run.summary, "rounds").last().unwrap();
                let gate = get_field(last, "publication").unwrap();
                assert_eq!(get_u64(gate, "unverified"), Some(0), "{tag}: {gate:?}");
            }
            let Some(gcc) = &gcc else { continue };
            let returned = || {
                let program = run.root.join("gcc-prog");
                let mut build = gcc.command();
                // The driver looks for the linker on PATH.
                build.env("PATH", std::env::var_os("PATH").unwrap()).env("TMPDIR", &*run.root);
                build.arg(format!("-std={standard}")).arg("-w");
                build.arg(run.root.join("src/m.cpp")).arg("-o").arg(&program);
                let out = build.output().unwrap();
                assert!(out.status.success(), "{tag}: {}", String::from_utf8_lossy(&out.stderr));
                proc::program(program).status().unwrap().code().unwrap()
            };
            let before = returned();
            if !run.patch.is_empty() {
                let mut patch = proc::tool("patch");
                patch.args(["-s", "-p0", "-d"]).arg(run.root.join("src"));
                let status = patch.arg("-i").arg(run.root.join("final.patch")).status();
                assert!(status.unwrap().success(), "{tag}: {}", run.patch);
            }
            assert_eq!((before, returned()), (1, published), "{tag}: {}", run.patch);
        }
    }
}

/// More rows than a reader lists, all of using-shadows, which no plan moves
/// by themselves. They stay by design and stop nothing.
#[test]
fn wp571_more_stale_shadows_than_a_reader_lists() {
    let names: Vec<_> = (0..90).map(|n| format!("e{n}")).collect();
    let main = format!(
        "{WRAP}namespace legacy {{ enum class E {{ {} }}; int go() {{ return 3; }} }}\n\
         WRAP(namespace legacy {{ using enum E; }})\n\
         int main() {{ return legacy::go() - 3 + int(legacy::e0); }}\n",
        names.join(", ")
    );
    let run = migrate("wp571-shadows", &main, &[], "", LADDERS, None);
    assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
    assert!(run.patch.contains("acme::go()"), "{}", run.patch);
    assert!(rows(&run.summary, "refutations").is_empty(), "{:?}", run.summary);
}

/// The split entity is listed before 400 shadows, so it is repaired.
#[test]
fn wp571_a_split_is_listed_before_the_shadows() {
    let names: Vec<_> = (0..400).map(|n| format!("p{n}")).collect();
    let main = format!(
        "{WRAP}WRAP(namespace legacy {{ enum class E {{ {} }}; using enum E; }})\n{OPEN}{BOTH}",
        names.join(", ")
    );
    let run = migrate("wp571-listed", &main, &[("b.cpp", USER)], "", LADDERS, None);
    assert_eq!(run.stop(), "base_verified", "{:?}", run.summary);
    let [("legacy::f()", Some(_))] = run.splits("direct")[..] else { panic!("{:?}", run.summary) };
}

/// The internal functions of `m.cpp` move, those of `b.cpp` have the same
/// keys and stay. Each is a row for the reader of `m.cpp`, and none is
/// evidence. With more than it lists, one could be a split entity.
#[test]
fn wp571_an_unlisted_unit_never_passes() {
    for (n, stop) in [(60, "refusal_free"), (70, "unattributed_split")] {
        let each =
            |text: &str| -> String { (0..n).map(|i| text.replace('#', &i.to_string())).collect() };
        let functions =
            format!("namespace legacy {{ {}}}\n", each("static int f#() { return 0; } "));
        let calls = each("+ legacy::f#() ");
        let main = format!("{functions}int main() {{ return 0 {calls}; }}\n");
        let other = format!("#include \"dep/d.h\"\n{functions}int g() {{ return DEP(); }}\n");
        let header = format!("#define DEP() 0 {calls}\n");
        let extra = [("b.cpp", other.as_str()), ("dep/d.h", header.as_str())];
        let run = migrate(&format!("wp571-unlisted-{n}"), &main, &extra, "", LADDERS, None);
        assert_eq!(run.stop(), stop, "{:?}", run.summary);
        assert_eq!(run.patch.is_empty(), n == 70, "{}", run.patch);
        let issues = rows(&run.summary, "refutations");
        if n == 60 {
            assert!(issues.is_empty(), "{:?}", run.summary);
            continue;
        }
        let [row] = issues else { panic!("{:?}", run.summary) };
        assert_eq!((get_str(row, "why"), get_u64(row, "omitted")), (Some("unlisted"), Some(6)));
        assert_eq!(get_field(row, "pin"), Some(&Value::Null));
    }
}

/// A run with one judge round. It pins the splits that are listed, and the
/// terminal check, which chooses nothing, finds the rest.
#[test]
fn wp571_a_split_at_the_terminal_check_is_unresolved() {
    let root = test_root("wp571-terminal");
    let mut main = String::new();
    for i in 0..70 {
        writeln!(
            main,
            "#define B{i}(N) namespace legacy {{ void g{i}(); }} namespace N {{ void g{i}() {{}} }}\nB{i}(legacy)"
        )
        .unwrap();
    }
    main += "int main() { legacy::g0(); }\n";
    let summary = run_configured(&root, "1", &main, "", &[], LADDERS, |_| {});
    assert_eq!(get_str(&summary, "stop_reason"), Some("unresolved_split"), "{summary:?}");
    assert_eq!(rows(&summary, "refutations").len(), 70, "{summary:?}");
    assert_eq!(fs::read_to_string(root.join("final.patch")).unwrap(), "");
}
