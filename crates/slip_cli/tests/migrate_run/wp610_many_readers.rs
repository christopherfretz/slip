//! WP-610. More programs with one macro text for several readers. Each of
//! them runs at C++17, C++20 and C++23, and returns the same value before and
//! after ([`migrate_at`]).
use super::one_pass::by_digest;
use super::wp438_judge::{run_configured, run_text};
use super::wp463_ladders::{report, rows};
use super::wp571_split::{Run, migrate_at, migrate_flags, steps_change_files};
use super::wp584_compilers::code_at;
use super::wp636_stays::{answered, control};
use super::wp820_holds::{origin, states};
use super::*;
use std::collections::BTreeSet;

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
/// `EXPECT` also makes a string of its argument.
const STR: &str = "#pragma once
int check(const char *text, int value);
#define EXPECT(V) check(#V, V)
";
const LIB: &str = "#include \"t.h\"
int check(const char *text, int value) { return text[0] ? value : -1; }
";
const TWO: &str = "namespace legacy { namespace detail {
inline int Take(int) { return 3; }
inline int Take(long) { return 4; }
} }
#define EXPECT_TAKE(E) EXPECT(legacy::detail::Take(E))
";
/// An overload that is a better match for `short`, at the destination.
const SHORT: &str =
    "namespace acme { namespace detail { inline int Take(short) { return 9; } } }\n";
/// The first reader of most programs. It takes `Take(int)`.
const MAIN: &str = "int b(); int c(); int main() { return EXPECT_TAKE(1) * 10 + b() + c(); }\n";

struct Program<'a> {
    name: &'a str,
    header: &'a str,
    units: [&'a str; 3],
    outcome: Outcome<'a>,
}

/// It is the same in both ladder modes.
#[derive(Clone, Copy)]
enum Outcome<'a> {
    /// The macros that the published image has the new name in.
    Moves(&'a [&'a str]),
    /// Nothing is published. The reasons why the first judged image, the one
    /// with every new text, is refused. The rows of its readers in the judged
    /// control, and what stays for them.
    Stays(&'a [&'a str], &'a [&'a str], &'a str),
    /// [`Stays`] where only the judged control proposes a text. The reasons are those of
    /// that mode, and the ladders have [`NOT_WRITTEN`].
    StaysProposed(&'a [&'a str], &'a [&'a str], &'a str),
}
use Outcome::{Moves, Stays, StaysProposed};

const TAKE_MOVES: Outcome<'_> = Moves(&["EXPECT_TAKE"]);
/// An expansion selects another function in the image, or nobody knows which.
/// Then the digest of its reader differs too.
const COMPARED: &[&str] = &["finding", "spelling"];
/// The comparison has nothing against the text, only the digest has.
const DIGEST: &[&str] = &["finding"];
/// No reader proposes a new text for the macro, and with the old one the image
/// does not parse.
const NOT_WRITTEN: &[&str] = &["diagnostic"];

/// The second reader selects another overload in the image.
const CHANGED: &[&str] = &["b.cpp: finding: Changed"];
const TAKE_STAYS: Outcome<'_> = Stays(COMPARED, CHANGED, BOTH_STAY);
const BOTH_STAY: &str =
    "refuted_name: legacy::detail::Take(int); refuted_name: legacy::detail::Take(long)";
/// No reader finds the old namespace.
const NO_LEGACY: &[&str] = &[
    "b.cpp: diagnostic: use of undeclared identifier 'legacy'",
    "c.cpp: diagnostic: use of undeclared identifier 'legacy'",
    "m.cpp: diagnostic: use of undeclared identifier 'legacy'",
];

/// Why the first judged image is refused. The comparison by expansion names the
/// text in the macro, a row for another place does not count.
fn reasons<'a>(run: &'a Run, header: &str) -> BTreeSet<&'a str> {
    let first = &rows(report(&run.summary), "blame")[0];
    let refuted = rows(first, "refutations").iter().filter(|r| {
        let evidence = r.get("evidence").unwrap();
        if get_str(evidence, "why") != Some("denotes_other") {
            return true;
        }
        let target = r.get("target").unwrap();
        let [lo, hi] = ["lo", "hi"].map(|at| get_u64(target, at).unwrap() as usize);
        get_str(target, "path").unwrap().ends_with("/t.h")
            && header[lo..hi] == *"legacy::detail::Take"
            && header[..lo].lines().last().unwrap().starts_with("#define ")
    });
    refuted.map(|r| get_str(r, "reason").unwrap()).collect()
}

/// The macros that the patch writes again.
fn macros(run: &Run) -> Vec<&str> {
    let added = run.patch.lines().filter_map(|l| l.strip_prefix("+#define "));
    added.map(|l| l.split('(').next().unwrap()).collect()
}

impl Program<'_> {
    fn check(&self) {
        let units = self.units.map(|u| format!("#include \"t.h\"\n{u}"));
        let extra =
            [("t.h", self.header), ("lib.cpp", LIB), ("b.cpp", &units[1]), ("c.cpp", &units[2])];
        for standard in STANDARDS {
            for mode in ["--judged-control", "--site-ladders"] {
                let tag = format!("wp610-{}-{standard}{mode}", self.name);
                let run = migrate_at(standard, &tag, &units[0], &extra, "", &[mode], None);
                match self.outcome {
                    Moves(names) => {
                        assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
                        assert_eq!(macros(&run), names, "{tag}: {}", run.patch);
                    }
                    Stays(why, first, stays) | StaysProposed(why, first, stays) => {
                        let ladders = mode == "--site-ladders";
                        let proposed = matches!(self.outcome, StaysProposed(..));
                        let why = if ladders && proposed { NOT_WRITTEN } else { why };
                        assert_eq!(run.stop(), "base_verified", "{tag}: {:?}", run.summary);
                        assert!(run.patch.is_empty(), "{tag}: {}", run.patch);
                        let reasons = reasons(&run, self.header);
                        assert_eq!(reasons, why.iter().copied().collect(), "{tag}");
                        if mode == "--judged-control" {
                            answered(&run.root, &run.summary, first, "base_verified", &[stays]);
                        }
                    }
                }
            }
        }
    }
}

/// In one reader the same call selects `Take(int)` first and, after the
/// declaration at the destination, another one.
#[test]
fn wp610_one_of_two_equal_calls_in_a_reader_gets_a_better_match() {
    let _back_out = back_out::back_out();
    let b = format!(
        "int first() {{ return EXPECT_TAKE(short(1)); }}\n{SHORT}\
         int b() {{ return first() + EXPECT_TAKE(short(1)); }}\n"
    );
    Program {
        name: "one-of-two",
        header: &format!("{STR}{TWO}"),
        units: [MAIN, &b, "int c() { return EXPECT_TAKE(1L); }\n"],
        outcome: Stays(COMPARED, &["b.cpp: finding: Changed x2"], BOTH_STAY),
    }
    .check();
}

/// The better match is in an operand that is not evaluated.
#[test]
fn wp610_a_better_match_in_an_operand_of_sizeof_counts() {
    let _back_out = back_out::back_out();
    let b = format!(
        "{SHORT}int b() {{ return sizeof(EXPECT_TAKE(short(1))) + \
         sizeof(legacy::detail::Take(short(1))); }}\n"
    );
    let c = "template <class T> int d() {
  if constexpr (sizeof(T) == 1) { return EXPECT_TAKE(1L); }
  return 1;
}
int c() { return EXPECT_TAKE(1L) + d<char>() + d<int>(); }\n";
    Program {
        name: "sizeof",
        header: &format!("{STR}{TWO}"),
        units: [MAIN, &b, c],
        outcome: Stays(COMPARED, &["b.cpp: binding", "b.cpp: finding: Changed"], BOTH_STAY),
    }
    .check();
}

const TEMPLATES: &str = "namespace legacy { namespace detail {
template <class T> inline int Take(T) { return 3; }
template <class T> inline int Take(T *) { return 4; }
} }
#define EXPECT_TAKE(E) EXPECT(legacy::detail::Take(E))
";

/// One reader selects an explicit specialization, one the other template.
#[test]
fn wp610_a_reader_with_an_explicit_specialization() {
    let _back_out = back_out::back_out();
    let c = "namespace legacy { namespace detail {
template <> inline int Take<char>(char) { return 7; }
} }
int c() { return EXPECT_TAKE('a'); }\n";
    let better = "namespace acme { namespace detail {
template <class T> inline int Take(const T *) { return 9; }
} }\n";
    let b = "int b() { const int v = 1; return EXPECT_TAKE(&v); }\n";
    let stays = "refuted_name: legacy::detail::Take; refuted_name: legacy::detail::Take";
    let stays = Stays(COMPARED, CHANGED, stays);
    for (name, b, outcome) in
        [("specialization", b, TAKE_MOVES), ("better-template", &format!("{better}{b}"), stays)]
    {
        Program { name, header: &format!("{STR}{TEMPLATES}"), units: [MAIN, b, c], outcome }
            .check();
    }
}

const INNER: &str = "#define INNER(E) legacy::detail::Take(E)
int b() { return OUTER(INNER(1)); }\n";
const WRAPPERS: &str = "#define OUTER(E) EXPECT(E + 1)
#define PLAIN(E) (E + 1)
#define SECOND(E) EXPECT_TAKE(E)
";

/// An expansion through a second macro, or in the argument of one that
/// makes no string.
#[test]
fn wp610_an_expansion_through_another_macro() {
    let _judge = by_digest();
    for (name, b) in [
        ("second", "int b() { return SECOND(1L) + SECOND(1); }\n"),
        ("plain", "int b() { return PLAIN(EXPECT_TAKE(1L)) + PLAIN(SECOND(1)); }\n"),
    ] {
        Program {
            name,
            header: &format!("{STR}{TWO}{WRAPPERS}"),
            units: [MAIN, b, "int c() { return EXPECT_TAKE(1L); }\n"],
            outcome: TAKE_MOVES,
        }
        .check();
    }
}

/// A KNOWN LIMIT, not wanted behaviour. `OUTER(EXPECT_TAKE(1))` makes a string
/// of an argument that has a string of the moved name in it. Verify follows a
/// name in a string to the place where it is written, but not through a second
/// string, so the text of the outer one counts as changed. It is so with one
/// function too. In `one-inner` the inner macro makes no string, and the names move.
///
/// Behaviour changed (WP-1055): in `deep` each reader takes the name as both overloads.
/// Such a reader proposed no text, so the image did not parse. Now it proposes the one
/// that both need, and is refused as the reader of `one-outer` is.
#[test]
fn wp610_limit_an_expansion_in_a_stringised_argument_stays() {
    let _back_out = back_out::back_out();
    let one = "namespace legacy { namespace detail { inline int Take(int) { return 3; } } }
#define EXPECT_TAKE(E) EXPECT(legacy::detail::Take(E))\n";
    let int = "int c() { return EXPECT_TAKE(2); }\n";
    let deep = "int b(); int c();
int main() { return EXPECT_TAKE(EXPECT_TAKE(1L)) * 10 + b() + c(); }\n";
    let stays = "finding: Changed: all that b.cpp reads: legacy::detail::Take(int)";
    let stays = Stays(DIGEST, CHANGED, stays);
    let all_changed =
        &["b.cpp: finding: Changed", "c.cpp: finding: Changed", "m.cpp: finding: Changed"];
    let both_stay = "finding: Changed: all that b.cpp reads; \
                     finding: Changed: all that c.cpp reads; \
                     finding: Changed: all that m.cpp reads: \
                     legacy::detail::Take(int); legacy::detail::Take(long)";
    for (name, declared, units, outcome) in [
        ("one-outer", one, [MAIN, "int b() { return OUTER(EXPECT_TAKE(1)); }\n", int], stays),
        ("one-inner", one, [MAIN, INNER, int], Moves(&["INNER", "EXPECT_TAKE"])),
        ("one-self", one, [MAIN, "int b() { return EXPECT_TAKE(EXPECT_TAKE(1)); }\n", int], stays),
        (
            "deep",
            TWO,
            [
                deep,
                "int b() { return OUTER(EXPECT_TAKE(1L)) + OUTER(SECOND(1)); }\n",
                "int c() { return SECOND(OUTER(SECOND(1L))); }\n",
            ],
            Stays(DIGEST, all_changed, both_stay),
        ),
    ] {
        Program { name, header: &format!("{STR}{declared}{WRAPPERS}"), units, outcome }.check();
    }
}

/// The same with a better match for the inner call of one reader.
#[test]
fn wp610_a_nested_call_with_a_better_match() {
    let _back_out = back_out::back_out();
    let b = format!("{SHORT}int b() {{ return OUTER(SECOND(1)) + OUTER(SECOND(short(1))); }}\n");
    Program {
        name: "nested-better",
        header: &format!("{STR}{TWO}{WRAPPERS}"),
        units: [MAIN, &b, "int c() { return SECOND(1L); }\n"],
        outcome: TAKE_STAYS,
    }
    .check();
}

/// Around the expansions of two readers, namespaces called `acme` have other
/// functions. The new text has to start at the global namespace.
#[test]
fn wp610_a_nested_namespace_with_the_name_of_the_destination() {
    let _judge = by_digest();
    let shadow = |ty: &str| {
        format!(
            "namespace q {{ namespace acme {{ namespace detail {{
inline int Take({ty}) {{ return 9; }}
}} }}"
        )
    };
    let b = format!(
        "{}\nint in() {{ return EXPECT_TAKE(1); }} }}\nint b() {{ return q::in(); }}\n",
        shadow("int")
    );
    let c = format!(
        "namespace legacy {{ {}\nint in() {{ return EXPECT_TAKE(1L); }} }} }}
int c() {{ return legacy::q::in(); }}\n",
        shadow("long")
    );
    Program {
        name: "shadow",
        header: &format!("{STR}{TWO}"),
        units: [MAIN, &b, &c],
        outcome: TAKE_MOVES,
    }
    .check();
}

/// `SHOW` puts the text in a string and calls nothing.
const SHOW: &str = "#define TEXT(E) check(#E, 2)\n#define SHOW(E) TEXT(legacy::detail::Take(E))\n";

/// The two texts are in two functions, see the test after this one.
#[test]
fn wp610_a_string_of_another_macro_without_the_call() {
    let _judge = by_digest();
    Program {
        name: "show",
        header: &format!("{STR}{TWO}{SHOW}"),
        units: [
            MAIN,
            "int d() { return SHOW(1L); }\nint b() { return d() + EXPECT_TAKE(1L); }\n",
            "int c() { return EXPECT_TAKE(1L); }\n",
        ],
        outcome: TAKE_MOVES,
    }
    .check();
}

/// WP-713 §3, a limit: the program above with both texts in one function. Only
/// `EXPECT_TAKE` calls the function and gets the new name. In the source the
/// texts are one constant, whose address the compiler loads once, and in the
/// image they are two. So the image has other instructions, and is refused. It
/// is right: the option publishes it for that file, and it returns the same.
#[test]
fn wp713_known_loss_one_text_that_becomes_two() {
    let _back_out = back_out::back_out();
    let header = format!("{STR}{TWO}{SHOW}");
    let extra = [
        ("t.h", &*header),
        ("lib.cpp", LIB),
        ("b.cpp", "#include \"t.h\"\nint b() { return SHOW(1L) + EXPECT_TAKE(1L); }\n"),
        ("c.cpp", "#include \"t.h\"\nint c() { return EXPECT_TAKE(1L); }\n"),
    ];
    let main = format!("#include \"t.h\"\n{MAIN}");
    for standard in STANDARDS {
        let flags = [&*format!("-std={standard}"), "-O2"];
        for (mode, stop) in
            [("--judged-control", "base_verified"), ("--site-ladders", "reader_not_accepted")]
        {
            let tag = format!("wp713-one-text-{standard}{mode}");
            let run = migrate_flags(&flags, &tag, &main, &extra, "", &[mode]);
            assert_eq!(run.stop(), stop, "{tag}: {:?}", run.summary);
            assert!(run.patch.is_empty(), "{tag}: {}", run.patch);
            // In the other files only the text of a printed argument changes (WP-713 §4).
            let [reader] = rows(&run.summary, "unconfirmed") else { panic!("{:?}", run.summary) };
            assert!(get_str(reader, "main").unwrap().ends_with("/b.cpp"), "{tag}: {reader:?}");
            assert_eq!(get_str(reader, "verify"), Some("verified"), "{tag}: {reader:?}");
            let why = get_str(reader, "reason").unwrap();
            assert!(why.starts_with("the compiler emits something else: "), "{tag}: {why}");
        }
        let root = test_root(&format!("wp713-one-text-released-{standard}"));
        let src = root.join("src");
        let release = format!("--publish-unconfirmed={}", src.join("b.cpp").display());
        let options = ["--judged-control", &release];
        let (code, said) = run_text(&root, "5", &main, "", &extra, (&options, standard), |db| {
            let raw = fs::read_to_string(db).unwrap();
            fs::write(db, raw.replace("\"-c\"", "\"-O2\", \"-c\"")).unwrap();
        });
        assert_eq!(code, 5, "{said}");
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        assert!(patch.contains("+#define EXPECT_TAKE(") && !patch.contains("+#define SHOW("));
        for image in [&[][..], &["-ivfsoverlay".into(), root.join("vfs.json").into_os_string()]] {
            let mut clang = oracle::oracle().link();
            clang.args(flags).args(image).args(["lib.cpp", "b.cpp", "c.cpp"].map(|f| src.join(f)));
            assert_eq!(code_at(standard, &root, clang, &src.join("m.cpp")), Some(40), "{patch}");
        }
    }
}

/// The call is in a template and its overload is known at the instantiation,
/// where one reader has a better match. If all calls are so (`only-dependent`), the
/// judged control proposes the renamed and rooted text (WP-1105 §1). The string that
/// `EXPECT` makes of it changes too, so the reader with the same overload is refused as well.
#[test]
fn wp610_a_dependent_call_with_a_better_match() {
    let _back_out = back_out::back_out();
    let template = "template <class T> int d(T v) { return EXPECT_TAKE(v); }\n";
    let main =
        format!("int b(); int c();\n{template}int main() {{ return d(1) * 10 + b() + c(); }}\n");
    let b = format!("{SHORT}{template}int b() {{ return d(short(1)) + d(1L); }}\n");
    let c = format!("{template}int c() {{ return d(1L); }}\n");
    // The conversions of the call in the template are rows of their own.
    let changed = ["b.cpp: finding: Changed", "b.cpp: finding: DerivedChanged x2"];
    let dependent = Stays(COMPARED, &changed, BOTH_STAY);
    let all_changed = [
        changed[0],
        changed[1],
        "c.cpp: finding: Changed",
        "c.cpp: finding: DerivedChanged",
        "m.cpp: finding: Changed",
        "m.cpp: finding: DerivedChanged",
    ];
    // A finding at the call in the template names no site, so all that is read stays.
    let all_stay = "finding: Changed: all that b.cpp reads; \
        finding: Changed: all that c.cpp reads; finding: Changed: all that m.cpp reads: \
        legacy::detail::Take(int); legacy::detail::Take(long)";
    for (name, units, outcome) in [
        ("dependent", [MAIN, &*b, "int c() { return EXPECT_TAKE(1L); }\n"], dependent),
        ("only-dependent", [&main, &b, &c], StaysProposed(DIGEST, &all_changed, all_stay)),
    ] {
        Program { name, header: &format!("{STR}{TWO}"), units, outcome }.check();
    }
}

/// Each of two names in one text has overloads.
#[test]
fn wp610_two_names_in_one_text() {
    let _back_out = back_out::back_out();
    let both = "#define BOTH(A, B) EXPECT(legacy::detail::Take(A) - legacy::detail::Take(B))\n";
    let main = "int b(); int c(); int main() { return BOTH(1L, 1) * 10 + b() + c(); }\n";
    let c = "int c() { return BOTH(1, 1) + BOTH(1L, 1L) + EXPECT_TAKE(1L); }\n";
    let better = format!("{SHORT}int b() {{ return BOTH(1, short(1)) + 7; }}\n");
    for (name, b, outcome) in [
        ("two-names", "int b() { return BOTH(1, 1L) + 5; }\n", Moves(&["EXPECT_TAKE", "BOTH"])),
        ("two-names-better", &better, TAKE_STAYS),
    ] {
        Program { name, header: &format!("{STR}{TWO}{both}"), units: [main, b, c], outcome }
            .check();
    }
}

/// The macro names the function without a qualifier, for callers in its
/// namespace. They stay, so the name needs one: text is added, and it is the
/// same for readers that select different overloads.
#[test]
fn wp610_a_qualifier_is_added_for_readers_of_different_overloads() {
    let _judge = by_digest();
    let overloads = "namespace legacy {
inline int Take(int) { return 3; }
inline int Take(long) { return 4; }
}
#define EXPECT_TAKE(E) EXPECT(Take(E))
";
    let main = "#include \"t.h\"
int b();
namespace legacy { static int first() { return EXPECT_TAKE(1); } }
int main() { return legacy::first() * 10 + b(); }\n";
    let b = "#include \"t.h\"
namespace legacy { static int second() { return EXPECT_TAKE(1L); } }
int b() { return legacy::second(); }\n";
    let header = format!("{STR}{overloads}");
    let extra = [("t.h", &*header), ("lib.cpp", LIB), ("b.cpp", b)];
    let stay = "stay legacy::first\nstay legacy::second\n";
    for standard in STANDARDS {
        for mode in ["--judged-control", "--site-ladders"] {
            let tag = format!("wp610-qualifier-{standard}{mode}");
            let run = migrate_at(standard, &tag, main, &extra, stay, &[mode], None);
            assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
            let text = "\n+#define EXPECT_TAKE(E) EXPECT(::acme::Take(E))\n";
            assert!(run.patch.contains(text), "{tag}: {}", run.patch);
            assert_eq!(rows(report(&run.summary), "blame").len(), 1, "{tag}: one judgment");
        }
    }
}

/// No edit may touch the macro, and with the old text the image does not parse.
#[test]
fn wp610_a_macro_in_a_read_only_header_stays() {
    let _back_out = back_out::back_out();
    let (overloads, own) = TWO.split_at(TWO.find("#define").unwrap());
    let header = format!("{STR}{overloads}");
    let unit = |rest: &str| format!("#include \"t.h\"\n#include \"dep/m.h\"\n{rest}");
    let main = unit("int b(); int main() { return EXPECT_TAKE(1) * 10 + b(); }\n");
    let b = unit("int b() { return EXPECT_TAKE(1L); }\n");
    let extra = [("t.h", &*header), ("lib.cpp", LIB), ("b.cpp", &b), ("dep/m.h", own)];
    for standard in STANDARDS {
        for mode in ["--judged-control", "--site-ladders"] {
            let tag = format!("wp610-read-only-{standard}{mode}");
            let run = migrate_at(standard, &tag, &main, &extra, "", &[mode], None);
            assert_eq!(run.stop(), "base_verified", "{tag}: {:?}", run.summary);
            assert!(run.patch.is_empty(), "{tag}: {}", run.patch);
            assert_eq!(reasons(&run, &header), BTreeSet::from(["diagnostic"]), "{tag}");
            if mode == "--judged-control" {
                // What the refused invocations name stays, no file (WP-898).
                let stays = "refuted_name: legacy::detail::Take(int); \
                             refuted_name: legacy::detail::Take(long)";
                let first = [NO_LEGACY[0], NO_LEGACY[2]];
                answered(&run.root, &run.summary, &first, "base_verified", &[stays]);
            }
        }
    }
}

/// A comment of one reader has a byte that is no UTF-8. Kiln decodes the file
/// again, and its offsets are no longer those of the bytes. So the reader's
/// call has no place, and the macro stays. With an `e` there it moves.
#[test]
fn wp709_a_reader_that_was_decoded_again_has_no_place_for_its_call() {
    let _back_out = back_out::back_out();
    let header = format!("{STR}{TWO}");
    let main = "#include \"t.h\"\nint b(); int main() { return EXPECT_TAKE(1) * 10 + b(); }\n";
    let b = "#include \"t.h\"\nint b() { return EXPECT_TAKE(1L); }\n";
    for (name, first, standards) in
        [("latin1", &b"// \xE9\n"[..], &STANDARDS[..]), ("ascii", b"// e\n", &["c++20"])]
    {
        for standard in standards {
            for mode in ["--judged-control", "--site-ladders"] {
                let tag = format!("wp709-{name}-{standard}{mode}");
                let root = test_root(&tag);
                let extra = [("t.h", &*header), ("lib.cpp", LIB), ("b.cpp", b)];
                run_configured(&root, "5", main, "", &extra, &[mode], |db| {
                    fs::write(root.join("src/b.cpp"), [first, b.as_bytes()].concat()).unwrap();
                    let raw = fs::read_to_string(db).unwrap();
                    assert!(raw.contains("-std=c++20"));
                    fs::write(db, raw.replace("-std=c++20", &format!("-std={standard}"))).unwrap();
                });
                let patch = fs::read(root.join("final.patch")).unwrap_or_default();
                let patch = String::from_utf8_lossy(&patch);
                assert_eq!(
                    patch.contains("+#define EXPECT_TAKE"),
                    name == "ascii",
                    "{tag}: {patch}"
                );
            }
        }
    }
}

/// A KNOWN LIMIT, not wanted behaviour (WP-701 is to lift it). Each reader
/// has a header of its own with the one overload it calls. The new text is
/// right for both, but the edit has the key of one of the two functions and
/// the other reader does not declare that one. It is enough if both units
/// include both headers.
#[test]
fn wp610_limit_each_reader_declares_its_own_overload() {
    let _back_out = back_out::back_out();
    let header = format!("{STR}#define EXPECT_TAKE(E) EXPECT(legacy::detail::Take(E))\n");
    let take = |ty, value| {
        format!(
            "#pragma once
namespace legacy {{ namespace detail {{ inline int Take({ty}) {{ return {value}; }} }} }}\n"
        )
    };
    let (a, b) = (take("int", 3), take("long", 4));
    for (name, own, other) in
        [("own", ["a.h", "a.h"], ["b.h", "b.h"]), ("own-both", ["a.h", "b.h"], ["a.h", "b.h"])]
    {
        let unit = |of: [&str; 2], rest: &str| {
            let of = of.map(|h| format!("#include \"{h}\"\n")).concat();
            format!("#include \"t.h\"\n{of}{rest}")
        };
        let main = unit(own, "int b(); int main() { return EXPECT_TAKE(1) * 10 + b(); }\n");
        let second = unit(other, "int b() { return EXPECT_TAKE(1L); }\n");
        let extra =
            [("t.h", &*header), ("a.h", &a), ("b.h", &b), ("lib.cpp", LIB), ("b.cpp", &second)];
        for standard in STANDARDS {
            for (mode, stop) in
                [("--judged-control", "base_verified"), ("--site-ladders", "base_verified")]
            {
                let tag = format!("wp610-{name}-{standard}{mode}");
                let run = migrate_at(standard, &tag, &main, &extra, "", &[mode], None);
                if name == "own-both" {
                    assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
                    assert_eq!(macros(&run), ["EXPECT_TAKE"], "{tag}: {}", run.patch);
                    continue;
                }
                assert_eq!(run.stop(), stop, "{tag}: {:?}", run.summary);
                assert!(run.patch.is_empty(), "{tag}: {}", run.patch);
                if mode == "--judged-control" {
                    let stays = "refuted_name: legacy::detail::Take(int); \
                                 refuted_name: legacy::detail::Take(long)";
                    answered(&run.root, &run.summary, CHANGED, stop, &[stays]);
                    // Nothing moves in the next plan, which clears the finding.
                    let holds = rows(control(&run.summary), "holds");
                    assert_eq!(origin(&holds[0]), [("b.cpp", "finding", Some("Changed"))]);
                    assert_eq!(states(&run.summary), [(2, vec![(2, "cleared")])], "{tag}");
                    let control = control(&run.summary);
                    let first = rows(control, "stays")[0].get("unpublished").unwrap();
                    let [issue] = rows(first, "issues") else {
                        panic!("{tag}: {control:?}");
                    };
                    let what = ["cause", "why"].map(|key| get_str(issue, key).unwrap());
                    assert_eq!(what, ["spelling", "denotes_other"], "{tag}: {issue:?}");
                    assert!(get_str(issue, "file").unwrap().ends_with("/t.h"), "{tag}: {issue:?}");
                }
            }
        }
    }
}

/// An `#if` declares another function for each reader of one header function.
/// No string has the text, and the name moves. With a string it stays:
/// `wp610_limit_readers_of_one_text_with_other_kinds_of_entities_stay`.
#[test]
fn wp610_a_header_function_that_calls_another_overload_in_each_reader() {
    // Judged by the compiler: with the digest the readers' texts are joined (WP-1055), so
    // the first text is right for each of them and there is no second step.
    let header = format!(
        "{STR}namespace legacy {{ namespace detail {{
#ifdef ALT
inline int Take(long) {{ return 4; }}
#else
inline int Take(int) {{ return 3; }}
#endif
}} }}
static int shared() {{ return legacy::detail::Take(1); }}\n"
    );
    let main = "#include \"t.h\"\nint b(); int main() { return shared() * 10 + b(); }\n";
    let b = "#define ALT\n#include \"t.h\"\nint b() { return shared(); }\n";
    let extra = [("t.h", &*header), ("lib.cpp", LIB), ("b.cpp", b)];
    for standard in STANDARDS {
        for mode in ["--judged-control", "--site-ladders"] {
            let tag = format!("wp610-header-{standard}{mode}");
            let run = migrate_at(standard, &tag, main, &extra, "", &[mode], None);
            assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
            assert!(run.patch.contains("return ::acme::detail::Take(1);"), "{tag}: {}", run.patch);
            // The first text is refuted for one reader, and the next step
            // writes another one.
            let steps = steps_change_files(&tag, &run.root, &run.summary);
            assert_eq!(steps, usize::from(mode == "--judged-control"), "{tag}");
        }
    }
}
