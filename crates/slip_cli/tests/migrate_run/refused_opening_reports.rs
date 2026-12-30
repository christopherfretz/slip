//! WP-726 (`spec/migrate.md` §2.2, §9). What a run says of an opening that is
//! not written, and where the three modes end differently beside one. The
//! differences are STATED LIMITS: each mode publishes a right image or none.
use super::built::gcc;
use super::refused_openings::{
    ENGINE, End, FN, Files, LADDERS, MASK, ORDINARY, Ran, STANDARDS, header, run,
};
use super::wp630_known_base::both_gcc;
use super::wp636_stays::stays;
use super::*;

const OTHER: &str = "class Other {\npublic:\n  int o = 2;\n};\n";
/// One text that declares a class that stays and one that moves.
const BOTH: &str = "#define BOTH class Fn; class Mask;\nBOTH\n";
/// Another opening of both classes, and one of a function for each.
const SIZES: &str = "#pragma once\nnamespace legacy {\nclass Mask; class Other;
int size(const Mask &); int size(const Other &);\n}\n";
const SIZED: &str = "int legacy::size(const Mask &m) { return m.bits; }
int legacy::size(const Other &m) { return m.o; }\n";
const SUM: &str = "int main() { return legacy::size(legacy::Mask()) + \
                   legacy::size(legacy::Other()); }\n";

fn main_file(headers: &[&str], text: &str) -> (&'static str, String) {
    let includes: Vec<_> = headers.iter().map(|h| format!("#include \"{h}\"\n")).collect();
    ("m.cpp", includes.concat() + text)
}

/// `a.h` has the only opening of `Mask` and `Other`, and its cut is refused.
fn one_header() -> Files {
    let mut files = header(&[BOTH, FN, MASK, OTHER].concat(), false);
    let main = "int main() { return legacy::Mask().bits + legacy::Other().o; }\n";
    files.push(main_file(&["a.h"], main));
    files
}

/// How many units move and how many stay.
fn moves(ran: &Ran) -> [u64; 2] {
    let census = ran.summary.get("stayer_census").unwrap();
    ["movers", "stayers"].map(|side| get_u64(census, side).unwrap())
}

/// Each unit that stays, with its rule in the census.
fn rules(ran: &Ran) -> Vec<(String, String)> {
    let census = ran.summary.get("stayer_census").unwrap();
    let word = |row: &Value, key| get_str(row, key).unwrap().replace("legacy::", "");
    let rows = wp463_ladders::rows(census, "rows").iter();
    let mut rules: Vec<_> = rows.map(|r| (word(r, "name"), word(r, "rule"))).collect();
    rules.sort_unstable();
    rules
}

/// The cut of the only opening of two classes is refused, and the refusal
/// names one of them. Neither moves and no plan is made again. The census has
/// both with the word of the refusal, and none with `base`.
#[test]
fn a_mover_with_no_written_opening_is_named_with_the_refusal() {
    let gcc = gcc("a refused opening in one header");
    let files = one_header();
    for standard in STANDARDS {
        for mode in [ENGINE, LADDERS] {
            for passes in ["1", "2"] {
                let mode = [mode, &["--passes", passes]].concat();
                let ran = run("no-written", &files, standard, &mode, gcc.as_slice());
                let word = "-:stay_not_honoured".to_owned();
                let both = ["Mask", "Other"].map(|name| (name.to_owned(), word.clone()));
                assert_eq!(rules(&ran), both, "{standard} {mode:?}");
                let census = ran.summary.get("stayer_census").unwrap();
                let count = get_u64(census.get("by_rule").unwrap(), &word);
                assert_eq!(count, Some(2), "{standard} {mode:?}");
                assert_eq!(ran.stop(), "base_verified", "{standard} {mode:?}");
                if passes == "1" {
                    assert_eq!(ran.kept(), [""; 0], "{standard} {mode:?}");
                }
            }
        }
    }
}

/// `Mask` has two openings, refused for two reasons. Its row has the reason of
/// the first in the order of the files.
#[test]
fn a_mover_of_two_openings_that_are_not_written_is_named_with_the_first() {
    let word = "#pragma once\n#include \"dep.h\"\n#ifdef X\n#define WORD legacy\n#else
#define WORD legacy\n#endif\nnamespace WORD {\n";
    let word = [word, MASK, OTHER, "}\n"].concat();
    let both = ["#pragma once\n#include \"dep.h\"\nnamespace legacy {\n", BOTH, "}\n"].concat();
    let main = "int main() { return legacy::Mask().bits + legacy::Other().o; }\n";
    let gcc = gcc("two refused openings");
    for (tag, a, b, mask) in [
        ("word-first", &word, &both, "-:macro_body"),
        ("word-last", &both, &word, "-:stay_not_honoured"),
    ] {
        let headers = [("a.h", a.clone()), ("b.h", b.clone())];
        let files: Files = headers.into_iter().chain([main_file(&["a.h", "b.h"], main)]).collect();
        let expected = [("Mask", mask), ("Other", "-:macro_body")];
        for standard in STANDARDS {
            for mode in [ENGINE, LADDERS] {
                let ran = run(tag, &files, standard, mode, gcc.as_slice());
                let expected = expected.map(|(name, rule)| (name.to_owned(), rule.to_owned()));
                assert_eq!(rules(&ran), expected, "{tag} {standard} {mode:?}");
                assert_eq!(ran.stop(), "base_verified", "{tag} {standard} {mode:?}");
            }
        }
    }
}

/// STATED LIMIT. The ordinary mode can publish more than the other two. It
/// keeps what the refusal names after its first round and plans again. The
/// others plan again for a mover that the image divides, and none is here.
#[test]
fn limit_one_refused_header_moves_only_in_the_ordinary_mode() {
    let gcc = gcc("a refused opening in one header");
    let files = one_header();
    let ends: [(_, End); 3] = [
        (ENGINE, ("base_verified", &[])),
        (LADDERS, ("base_verified", &[])),
        (ORDINARY, ("refusal_free", &["a.h", "m.cpp"])),
    ];
    for standard in STANDARDS {
        for (mode, end) in ends {
            let ran = run("one-header", &files, standard, mode, gcc.as_slice());
            assert_eq!((ran.stop(), &ran.published(&files)[..]), end, "{standard} {mode:?}");
        }
    }
}

/// Six functions stay in an opening that cannot be cut, and nothing uses them.
/// The three modes publish the same patch.
#[test]
fn the_three_modes_can_agree_beside_a_refused_opening() {
    let six: Vec<_> = (1..=6).map(|i| format!("struct T{i} {{ int a = 1; }};\n")).collect();
    let puts = (1..=6).map(|i| format!("inline int put(const T{i} &) {{ return {i}; }}\n"));
    let mut files = header(&[FN, &puts.collect::<String>()].concat(), true);
    let kind = "#include \"kind.h\"\n";
    files[0].1 = files[0].1.replace(kind, &format!("{kind}#include \"frag.h\"\n"));
    let frag = format!("#pragma once\nnamespace legacy {{\n{}}}\n", six.concat());
    let main = "int main() { return legacy::T1{}.a + 2; }\n";
    files.extend([("frag.h", frag), main_file(&["a.h"], main)]);
    let gcc = gcc("a refused opening with a function for each type");
    for standard in STANDARDS {
        let patches = [ENGINE, LADDERS, ORDINARY].map(|mode| {
            let ran = run("agree", &files, standard, mode, gcc.as_slice());
            // The ordinary mode has no report of its places.
            if mode != ORDINARY {
                assert_eq!(ran.refused(), ["a.h"], "{standard} {mode:?}");
            }
            let changed = ["a.h", "frag.h", "kind.h", "m.cpp"];
            assert_eq!(ran.published(&files), changed, "{standard} {mode:?}");
            assert_eq!(moves(&ran)[0], 7, "{standard} {mode:?}");
            let overlay = get_str(&ran.summary, "overlay").unwrap();
            changed.map(|name| ran.text(overlay, name))
        });
        assert!(patches.iter().all(|patch| *patch == patches[0]), "{standard}: {patches:?}");
    }
}

/// STATED LIMIT. A template of the dependency calls `==` for `Mask` and for
/// `Other`, and the refused opening defines both. `Mask` stays before the
/// first image and its operator does not, so that image is rejected. The
/// ladders keep the operator too and publish the rest. The engine has no step
/// for a diagnostic in the template and keeps all that the reader reads.
#[test]
fn limit_a_rejection_after_a_mover_stays_ends_the_engine_and_not_the_ladders() {
    let _back_out = back_out::back_out();
    let equal = "inline bool operator==(const Mask &a, const Mask &b) { return a.bits == b.bits; }
inline bool operator==(const Other &a, const Other &b) { return a.o == b.o; }\n";
    let main = "int main() { return legacy::same(legacy::Mask(), legacy::Mask()) + \
                legacy::same(legacy::Other(), legacy::Other()) + \
                legacy::size(legacy::Mask()); }\n";
    let mut files = header(&[BOTH, FN, MASK, OTHER, equal].concat(), false);
    let main = [SIZED, main].concat();
    files.extend([("c.h", SIZES.into()), main_file(&["a.h", "c.h"], &main)]);
    let ends: [(_, u64, End); 3] = [
        (ENGINE, 0, ("base_verified", &[])),
        (LADDERS, 4, ("refusal_free", &["a.h", "c.h", "m.cpp"])),
        (ORDINARY, 0, ("refusal_free", &[])),
    ];
    let gcc = gcc("operators in a refused opening");
    for standard in STANDARDS {
        for (mode, moved, end) in ends {
            let ran = run("operators", &files, standard, mode, gcc.as_slice());
            let at = format!("{standard} {mode:?}");
            assert_eq!((ran.stop(), &ran.published(&files)[..]), end, "{at}");
            assert_eq!(moves(&ran), [moved, 6 - moved], "{at}");
            if mode != ORDINARY {
                assert_eq!(ran.kept(), ["a.h: Mask (stay_not_honoured, named)"], "{at}");
            }
        }
    }
}

/// `a.h` cannot be cut and holds `pick` for the first `picks` types of `t.h`,
/// which nothing calls. `u.h` names a class that stays through a macro of the
/// dependency, an error in any image that moves its function.
fn error_elsewhere(picks: usize, types: &str, main: &str) -> Files {
    let pick = |i| format!("inline int pick(const T{i} &) {{ return 3; }}\n");
    let picks: String = (0..picks).map(pick).collect();
    let mut files = header(&[FN, &picks].concat(), true);
    let kind = "#include \"kind.h\"\n";
    files[0].1 = files[0].1.replace(kind, &format!("{kind}#include \"t.h\"\n"));
    let user = "#pragma once\n#include \"made.h\"\n#include \"a.h\"\nnamespace legacy {
inline int use() { return MADE().n; }\n}\n";
    let main = format!("int main() {{ return {main} + legacy::use(); }}\n");
    files.extend([
        ("../dep/made.h", "#pragma once\n#define MADE() Fn{}\n".into()),
        ("t.h", format!("#pragma once\nnamespace legacy {{\n{types}}}\n")),
        ("u.h", user.into()),
        main_file(&["u.h"], &main),
    ]);
    files
}

/// STATED LIMIT. The engine can publish where the ladders do not. Only it has a
/// step after a rejection that keeps the unit around an error (`use`).
#[test]
fn limit_an_error_elsewhere_ends_the_ladders_and_not_the_engine() {
    let _back_out = back_out::back_out();
    let gcc = both_gcc();
    let class = |i| format!("struct T{i} {{ int a = {i}; }};\n");
    let six: String = (0..6).map(class).collect();
    let tied = "struct T0 { int a = 0; };\nstruct T1 { int a = 0; };
class D0 { friend struct T0; public: int d = 0; };\nstruct D1 : T1 { int e = 1; };\n";
    for (tag, files, moved, stay) in [
        ("error-six", error_elsewhere(6, &six, "legacy::T1{}.a"), 7, 7),
        ("error-tied", error_elsewhere(2, tied, "legacy::D0().d + legacy::D1().e"), 5, 3),
    ] {
        for standard in STANDARDS {
            for (mode, sides) in
                [(ENGINE, [moved, stay]), (LADDERS, [0, moved + stay]), (ORDINARY, [moved, stay])]
            {
                let ran = run(tag, &files, standard, mode, &gcc);
                assert_eq!(moves(&ran), sides, "{tag} {standard} {mode:?}");
                let all = &["a.h", "kind.h", "m.cpp", "t.h"][..];
                let changed = if mode == LADDERS { &[] } else { all };
                assert_eq!(ran.published(&files), changed, "{tag} {standard} {mode:?}");
                if mode == ENGINE {
                    let kept = [(vec!["legacy::use()"], "diagnostic", vec!["m.cpp"])];
                    assert_eq!(stays(&ran.summary), kept, "{tag} {standard}");
                }
            }
        }
    }
}

/// STATED LIMIT of this rule with `--site-ladders`, and a KNOWN LOSS if nothing
/// that is compiled is compared. The cut of `a.h` is refused, so `Mask` stays
/// before the first image. Then verify finds another meaning of `hb`, which a
/// concept over `Mask` constrains. The compiled code is the same, and the image is
/// right: `hb` moves, the concept stays, and only the name that is written for it
/// is a qualified one after the move. The operands of `hb` have a unit then that
/// they do not have before, and such a row may be something else that was found
/// (WP-908 §3, a KNOWN LOSS; 9 of the 12 units moved without that rule). The engine
/// lets `hb` stay and publishes 8. The finding names no edit, the ladders have no
/// step for it, and they publish nothing, as with `--records-only`. With two passes
/// the rule of the cut is off. The first image does not
/// compile then, the ladders make `cc` and `hb` stay for the error, and publish 8,
/// seven of them classes that have nothing to do with `Mask`. The ordinary mode
/// publishes nothing, with or without this rule.
#[test]
fn limit_a_concept_over_a_class_that_stays_ends_the_ladders() {
    let _back_out = back_out::back_out();
    let each = |text: fn(usize) -> String| (0..6).map(text).collect::<String>();
    let types = each(|i| format!("struct T{i} {{ int a = {i}; }};\n"));
    let sum = each(|i| format!(" + legacy::T{i}{{}}.a"));
    let concept = "template <class T> concept HasBits = requires(T t) { t.bits; };\n";
    let mut files = header(&[FN, MASK, concept].concat(), true);
    let main = format!(
        "int legacy::cc(const Mask &m) {{ return hb(m); }}
int main() {{ return legacy::cc(legacy::Mask()) - 18{sum} + legacy::Z{{}}.z; }}\n"
    );
    let user = "#pragma once\n#include \"a.h\"\n#include \"c.h\"\n#include \"t.h\"
namespace legacy {\ntemplate <HasBits T> int hb(const T &t) { return t.bits + 5; }\n}\n";
    let again = "#pragma once\nnamespace legacy {\nclass Mask;\nint cc(const Mask &);\n}\n";
    let types = format!("{types}struct Z {{ int z = 0; }};\n");
    files.extend([
        ("c.h", again.into()),
        ("t.h", format!("#pragma once\nnamespace legacy {{\n{types}}}\n")),
        ("x.h", user.into()),
        main_file(&["x.h"], &main),
    ]);
    let gcc = both_gcc();
    let two = [LADDERS, &["--passes", "2"]].concat();
    let by_records = [LADDERS, &["--records-only"]].concat();
    for standard in ["c++20", "c++23"] {
        let modes = [(ENGINE, 8), (LADDERS, 0), (&by_records[..], 0), (ORDINARY, 0), (&two[..], 8)];
        for (mode, moved) in modes {
            let ran = run("concept", &files, standard, mode, &gcc);
            assert_eq!(moves(&ran), [moved, 12 - moved], "{standard} {mode:?}");
            let changed = match moved {
                0 => &[][..],
                _ => &["kind.h", "m.cpp", "t.h"],
            };
            assert_eq!(ran.published(&files), changed, "{standard} {mode:?}");
        }
    }
}

/// One macro invocation divides `f`. After that judgment `f` stays, the opening
/// of `a.h` cannot be cut around it, and `Mask` stays in a second plan of the
/// rule. The ladders still report the split that they found before that plan.
#[test]
fn a_split_found_before_a_plan_of_the_rule_is_still_reported() {
    let mut files = header(&["int f();\n", MASK].concat(), true);
    let main = "#define OPEN namespace legacy
#define BOTH(M) OPEN { int f(); } namespace M { int f() { return 2; } }
BOTH(legacy)
namespace legacy { int g(const Mask &m) { return m.bits; } }
int main() { return legacy::f() + legacy::g(legacy::Mask()); }\n";
    let named = "#pragma once\nnamespace legacy {\nclass Mask;\nint g(const Mask &);\n}\n";
    files.extend([("c.h", named.into()), main_file(&["c.h", "a.h"], main)]);
    let gcc = both_gcc();
    for standard in STANDARDS {
        let ran = run("late-split", &files, standard, LADDERS, &gcc);
        assert_eq!(moves(&ran)[0], 2, "{standard}");
        let found = wp463_ladders::rows(&ran.summary, "refutations").iter();
        let found = found.map(|r| (get_str(r, "cause"), get_str(r, "name")));
        let split = [(Some("split"), Some("legacy::f()"))];
        assert_eq!(found.collect::<Vec<_>>(), split, "{standard}");
    }
}

/// Only what the refusals name stays, and the first judgment publishes. The
/// explanation of the second plan has a line for each of them.
fn only_the_named_stay(tag: &str, files: &Files, kept: &str, changed: &[&str]) {
    let gcc = gcc("two refused openings");
    for standard in STANDARDS {
        for mode in [ENGINE, LADDERS] {
            let ran = run(tag, files, standard, mode, gcc.as_slice());
            assert_eq!(ran.kept(), [kept], "{standard} {mode:?}");
            assert_eq!(ran.published(files), changed, "{standard} {mode:?}");
            let ladders = wp463_ladders::rows(ran.keeping(), "rounds")[0].get("site_ladders");
            let steps = wp463_ladders::rows(ladders.unwrap(), "unwritten_openings");
            let units = steps.iter().flat_map(|step| wp463_ladders::rows(step, "units"));
            let lines = units.map(|unit| {
                let [key, why] = ["key", "reason"].map(|field| get_str(unit, field).unwrap());
                format!("adopted\t{key}\topening\t0\tunwritten_opening:{why}\tunit")
            });
            let explained = fs::read_to_string(ran.root.join("store/pins-explain.2")).unwrap();
            let adopted = explained.lines().filter(|line| line.starts_with("adopted\t"));
            assert!(adopted.eq(lines), "{standard} {mode:?}: {explained}");
        }
    }
}

/// Each directive declares `Fn`, which stays, and one mover. The other mover
/// of each opening can move once the named one stays.
const FIRST: &str = "namespace legacy {
#define TWO1 class Fn; class A1;
TWO1
class A1 { public: int v = 1; };
class A2 { public: int v = 0; };
}
";
const SECOND: &str = "namespace legacy {
#define TWO2 class Fn; class B1;
TWO2
class B1 { public: int v = 2; };
class B2 { public: int v = 0; };
}
";
const USES: &str = "#pragma once
namespace legacy {
class A1; class A2; class B1; class B2;
int of(const A1 &); int of(const A2 &); int of(const B1 &); int of(const B2 &);
}
";

fn four(mut files: Files) -> Files {
    let mut headers: Vec<_> = files.iter().map(|f| f.0).collect();
    headers.push("u.h");
    let of = |class| format!("int legacy::of(const {class} &x) {{ return x.v; }}\n");
    let main = "int main() { return legacy::of(legacy::A1()) + legacy::of(legacy::A2()) + \
                legacy::of(legacy::B1()) + legacy::of(legacy::B2()); }\n";
    let main = main_file(&headers, &(["A1", "A2", "B1", "B2"].map(of).concat() + main));
    files.extend([("u.h", USES.into()), main]);
    files
}

/// The first step is taken once for each opening, not once for each file.
#[test]
fn two_openings_of_one_file_each_have_a_first_step() {
    let text = ["#pragma once\n#include \"dep.h\"\n", FIRST, SECOND].concat();
    let kept = "a.h: A1 (stay_not_honoured, named), a.h: B1 (stay_not_honoured, named)";
    let changed = ["a.h", "m.cpp", "u.h"];
    only_the_named_stay("one-file", &four(vec![("a.h", text)]), kept, &changed);
}

/// Nor once for each offset.
#[test]
fn openings_at_one_offset_of_two_files_each_have_a_first_step() {
    let text = |body| ["#pragma once\n#include \"dep.h\"\n", body].concat();
    let kept = "a.h: A1 (stay_not_honoured, named), b.h: B1 (stay_not_honoured, named)";
    let headers = vec![("a.h", text(FIRST)), ("b.h", text(SECOND))];
    let changed = ["a.h", "b.h", "m.cpp", "u.h"];
    only_the_named_stay("one-offset", &four(headers), kept, &changed);
}

/// Two openings of `Mask` are refused. The report names the first in the order
/// of the files.
#[test]
fn a_mover_of_two_refused_openings_is_named_with_the_first() {
    let mut files = header(&[BOTH, FN, MASK, OTHER].concat(), false);
    let again = "#pragma once\n#include \"dep.h\"\nnamespace legacy {
#define AGAIN class Fn; class Mask;\nAGAIN\n}\n";
    let main = main_file(&["a.h", "b.h", "c.h"], &[SIZED, SUM].concat());
    files.extend([("b.h", again.into()), ("c.h", SIZES.into()), main]);
    let kept = "a.h: Mask (stay_not_honoured, named)";
    only_the_named_stay("two-refused", &files, kept, &["a.h", "c.h", "m.cpp"]);
}

/// The other opening of `Mask` is in a macro's body. It is written there.
#[test]
fn an_opening_that_a_macro_body_writes_counts_as_written() {
    let mut files = header(&[BOTH, FN, MASK, OTHER].concat(), false);
    let c = "#pragma once\n#define FWD namespace legacy { class Mask; }\nFWD\n\
             namespace legacy { class Other; int size(const Other &); }\n";
    let main = "int legacy::size(const Other &m) { return m.o; }\n\
                int main() { return legacy::Mask().bits + legacy::size(legacy::Other()); }\n";
    files.extend([("c.h", c.into()), main_file(&["c.h", "a.h"], main)]);
    let kept = "a.h: Mask (stay_not_honoured, named)";
    only_the_named_stay("macro-body", &files, kept, &["a.h", "c.h", "m.cpp"]);
}

/// `b.cpp` is in the database, but the run does not read it, so no image can be
/// judged. No plan is made for one either, and nothing is reported to stay.
#[test]
fn a_run_without_every_reader_keeps_no_mover_back() {
    let _back_out = back_out::back_out();
    let mut files = header(&[BOTH, FN, MASK, OTHER].concat(), false);
    let main = main_file(&["a.h", "c.h"], &[SIZED, SUM].concat());
    files.extend([("c.h", SIZES.into()), main, ("../b.cpp", "int g() { return 0; }\n".into())]);
    for standard in STANDARDS {
        for mode in [ENGINE, LADDERS] {
            let whole = run("every-reader", &files, standard, mode, &[]);
            assert_eq!(whole.kept(), ["a.h: Mask (stay_not_honoured, named)"], "{standard}");
            let part = [mode, &["--only", "src/m.cpp"]].concat();
            let part = run("one-reader", &files, standard, &part, &[]);
            assert_eq!(part.kept(), [""; 0], "{standard} {mode:?}");
            let stop = if mode == ENGINE { "incomplete_verification" } else { "verify_rejected" };
            assert_eq!(part.stop(), stop, "{standard} {mode:?}");
            assert_eq!(part.published(&files), [""; 0], "{standard} {mode:?}");
        }
    }
}
