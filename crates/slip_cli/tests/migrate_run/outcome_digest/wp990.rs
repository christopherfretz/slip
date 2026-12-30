//! WP-990, `spec/landed/migrate/WP-990.md`: what verify's records may have against a reader
//! is the same whether its digest is equal or equal but for texts. The programs are reduced
//! from real code. The compiler of the commands is the clang of the tests, where a test does
//! not say another one.
use super::super::emitted_images::gccs;
use super::super::plan_gaps::UNPLACED;
use super::super::wp463_ladders;
use super::wp979::{PARTS, overruled};
use super::wp982::{
    LINE, MODES, Run, STANDARDS, first_line, items as all_items, published, spelled, told,
};
use super::*;

const TEXTS: &str = "#pragma once
#define STR(x) (sizeof(x) ? #x : \"\")
#define SIZE(x) ((void)sizeof(x), sizeof(#x))
#define LENGTH(x) ((void)sizeof(x), len(#x))
#define CHECK_THROWS_AS(stmt, exc) \\
  do { bool caught = false; try { stmt; } catch (exc const &) { caught = true; } \\
    if (!caught) { report(\"Expected: \" #stmt \" throws \" #exc \".\"); } } while (false)
constexpr int len(const char *s) { int n = 0; while (s[n]) ++n; return n; }
inline void report(const char *) {}
inline int spot(int) { return 0; }
struct Msg { int n = 0; template <class T> Msg &operator<<(const T &) { n += sizeof(T); return *this; } };
template <class T> const char *who() { return __PRETTY_FUNCTION__; }
namespace legacy { constexpr int f(int) { return 1; } }
namespace acme { constexpr int f(long) { return 2; } }
#define CALL_F(x) f(x)\n";

/// Verify cannot decide the assertion of `Info`, which gets another key when the operator
/// moves in, nor its class. These rows differ, so they are findings of the reader, and the
/// digest and a compiler decide them (WP-877).
const OS: &str = "namespace acme {
struct OS { static constexpr int bits = 3; };
template <class T> struct limit { static constexpr int value = 8; };
}\n";
const INFO: &str = "#pragma once\n#include \"dep/dep.h\"\nnamespace acme {
template <class T> struct Info { static_assert(T::bits < limit<T>::value, \"x\"); };
}\n";
const ASSERTS: &str = "#include \"dep/dep.h\"
namespace legacy { enum Kind { A, B }; bool operator<(Kind, acme::OS); struct U { int n; }; }
#include \"dep/info.h\"
namespace legacy {
bool operator<(Kind, acme::OS) { return true; }
SAYS
}
int main() { return sizeof(acme::Info<acme::OS>) - 1 + !(legacy::A < acme::OS()) + legacy::says(); }\n";
const ASSERTS_ROWS: [&str; 3] = [
    "Added acme::Info::<static_assert>",
    "Changed acme::Info",
    "Removed acme::Info::<static_assert>",
];

/// Verify refuses the directive that names a namespace of which a part moves (WP-979).
const PART: &str = "namespace legacy::part::shared {
class Info { public: int v() const { return 1; } };
}\n";
const DIRECTIVE: &str = "#include \"dep/dep.h\"
#define SHARED part::shared
namespace legacy::part::shared { struct Own { int n; }; }
namespace legacy {
struct U { int n; };
using namespace SHARED;
int own(const Info *i) { return i ? i->v() : Own{0}.n; }
SAYS
}
int main() { return legacy::own(nullptr) + legacy::says(); }\n";
const DIRECTIVE_ROWS: [&str; 2] = [
    "Added acme::<using_directive acme::part::shared (the part the rule moves)>",
    "Removed legacy::<using_directive legacy::part::shared>",
];

/// A program with a finding of the class `proof`, and what refuses it. `SAYS` is a function
/// in which texts differ.
#[derive(Clone, Copy)]
struct Beside {
    tag: &'static str,
    dep: &'static str,
    main: &'static str,
    more: &'static [(&'static str, &'static str)],
    rows: &'static [&'static str],
    /// The records call the reader this.
    records: &'static str,
}

const PROGRAMS: [Beside; 2] = [
    Beside {
        tag: "asserts",
        dep: OS,
        main: ASSERTS,
        more: &[("dep/info.h", INFO)],
        rows: &ASSERTS_ROWS,
        records: "undecided",
    },
    Beside {
        tag: "directive",
        dep: PART,
        main: DIRECTIVE,
        more: &[],
        rows: &DIRECTIVE_ROWS,
        records: "refused",
    },
];

impl Beside {
    fn run(&self, standard: &str, (tag, says): (&str, &str), of: Of<'_>) -> Ended {
        let dep = format!("{TEXTS}{}", self.dep);
        let main = self.main.replace("SAYS", says);
        let more = [self.more, of.more].concat();
        let tag = format!("wp990-{}-{tag}", self.tag);
        let run = Run { tag: &tag, dep: &dep, main: &main, policy: of.policy, more: &more };
        run.by(of.compiler.unwrap_or(&clang()), standard, of.mode)
    }

    /// The rows of the reader that refuse it, in their order.
    fn with(&self, says: (&str, &str)) -> Vec<&'static str> {
        let own = (says == LITERAL).then_some("Changed legacy::says()");
        let mut rows: Vec<_> = self.rows.iter().copied().chain(own).collect();
        rows.sort_unstable();
        rows
    }

    fn kinds(&self) -> Vec<[&'static str; 2]> {
        let kind = |row: &&'static str| ["proof", row.split(' ').next().unwrap()];
        let mut kinds: Vec<_> = self.rows.iter().map(kind).collect();
        kinds.sort_unstable();
        kinds
    }
}

#[derive(Clone, Copy, Default)]
struct Of<'a> {
    mode: &'a [&'a str],
    policy: &'static str,
    more: &'a [(&'static str, &'static str)],
    compiler: Option<&'a Compiler>,
}

fn mode<'a>(mode: &'a [&'a str]) -> Of<'a> {
    Of { mode, ..Of::default() }
}

/// The compiler takes the first for a printed argument, so it accepts the reader itself where
/// verify cannot decide it. The second is one literal with two pieces, for which verify
/// refuses the function too.
const SPELLED: (&str, &str) = ("spelled", "int says() { report(STR(legacy::U)); return 0; }");
const LITERAL: (&str, &str) = (
    "literal",
    "void boom() { throw U(); }\nint says() { CHECK_THROWS_AS(boom(), legacy::U); return 0; }",
);
const NAMED: (&str, &str) = ("named", "int says() { report(who<U>()); return 0; }");
const BOTH: (&str, &str) =
    ("both", "int says() { report(STR(legacy::U)); report(who<U>()); return 0; }");

/// The reader is counted and listed as one that is accepted over the records, with its rows.
fn over_records(ended: &Ended, rows: &[&str], count: &str) {
    assert_eq!(PARTS.map(|key| ended.count(key).unwrap()), [1, 0, 0, 0], "{}", ended.out);
    let [(main, told)] = &overruled(ended)[..] else { panic!("{}", ended.out) };
    assert_eq!((*main, told.iter().eq(rows)), ("m.cpp", true), "{told:?}");
    let first = first_line(ended);
    assert!(first.contains(&format!(", waived 0, records_overruled 1, {count}")), "{first}");
    let line = "records overruled by an outcome digest equal but for texts: ";
    let line = ended.out.lines().find(|l| l.starts_with(line)).unwrap();
    assert!(rows.iter().all(|row| line.contains(row)), "{line}");
}

/// §1, §2: a spelled text beside rows of the records is accepted without a line. The row and
/// the text are both told.
#[test]
fn wp990_a_spelled_text_is_accepted_beside_findings() {
    let gccs = gccs("wp990_a_spelled_text_is_accepted_beside_findings");
    for compiler in gccs.into_iter().chain([clang()]) {
        for standard in STANDARDS {
            for program in PROGRAMS {
                for says in [SPELLED, LITERAL] {
                    for of in MODES {
                        let of = Of { compiler: Some(&compiler), ..mode(of) };
                        let ended = program.run(standard, says, of);
                        published(&ended, &compiler, standard, [0, 0]);
                        let refused = says == LITERAL;
                        let records = if refused { "refused" } else { program.records };
                        assert_eq!(ended.table(records, "equal_in_core"), 1, "{}", ended.out);
                        assert_eq!(spelled(&ended).0, [1, 1], "{}", ended.out);
                        assert_eq!(spelled(&ended).1[0][0], "m.cpp");
                        let alone = u64::from(of.mode == ONLY);
                        assert_eq!(ended.count("front_end_reading_only"), Some(alone));
                        if of.mode == FIRST && records == "undecided" {
                            // Its own compiler decides these rows, and overrules nothing.
                            assert!(overruled(&ended).is_empty(), "{}", ended.out);
                            continue;
                        }
                        let count = "spelled_text 1 readers / 1 rows";
                        over_records(&ended, &program.with(says), count);
                    }
                }
            }
        }
    }
}

/// §1: so is the text of a name, for which the line is needed as before.
#[test]
fn wp990_a_text_of_a_name_beside_findings_needs_the_line() {
    for standard in STANDARDS {
        for program in PROGRAMS {
            for (says, both) in [(NAMED, 0), (BOTH, 1)] {
                for of in MODES {
                    let ended = program.run(standard, says, mode(of));
                    let one = ["change/name_text", "name_text"];
                    assert_eq!(all_items(&ended), [one], "{}", ended.out);
                    assert!(overruled(&ended).is_empty(), "{}", ended.out);
                    let ended = program.run(standard, says, Of { policy: LINE, ..mode(of) });
                    published(&ended, &clang(), standard, [0, 0]);
                    let count = "waived_name_text 1 readers / 1 rows";
                    over_records(&ended, program.rows, count);
                    let (counts, rows) = told(&ended, "waived_name_text");
                    assert_eq!((counts, rows[0][1]), ([1, 1], "who<legacy::U>()"));
                    assert_eq!(spelled(&ended).0, [both; 2], "{}", ended.out);
                }
            }
        }
    }
}

/// §1: beside the same findings a value that the compiler computes from the text, a place, and
/// a call of another function stay refused, for the items of the records.
#[test]
fn wp990_other_code_beside_findings_stays_refused() {
    let changed = &["Changed"][..];
    let cases: [(&str, &str, &str, &[&str]); 6] = [
        (
            "argument",
            "int says() { Msg m; m << \"expected: \" << STR(legacy::U); return SIZE(legacy::U) == 0; }",
            "different",
            changed,
        ),
        ("size", "int says() { return SIZE(legacy::U) == 0; }", "different", changed),
        (
            "bound",
            "int says() { int a[SIZE(legacy::U)] = {0}; return a[0]; }",
            "different",
            changed,
        ),
        (
            "constant",
            "constexpr int L = LENGTH(legacy::U); int says() { return L == 0; }",
            "different",
            &["DerivedChanged"],
        ),
        (
            "place",
            "int says() { report(STR(legacy::U)); return legacy::U(), spot(__builtin_COLUMN()); }",
            "equal_in_core",
            &[],
        ),
        (
            "another",
            "int g() { return CALL_F(1); } int says() { report(STR(legacy::U)); return g() * 0; }",
            "different",
            changed,
        ),
    ];
    for (tag, says, unit, more) in cases {
        for standard in STANDARDS {
            for program in PROGRAMS {
                for of in MODES {
                    let ended = program.run(standard, (tag, says), mode(of));
                    let items = all_items(&ended);
                    for kind in more {
                        assert!(items.contains(&["proof", kind]), "{tag}: {items:?}");
                    }
                    for kind in program.kinds() {
                        assert!(items.contains(&kind), "{tag}: {items:?}");
                    }
                    assert_eq!(spelled(&ended).0, [0, 0], "{tag}: {}", ended.out);
                    assert!(overruled(&ended).is_empty(), "{tag}: {}", ended.out);
                    let table = ["accepted", "refused", "undecided"];
                    let table: u64 = table.iter().map(|of| ended.table(of, unit)).sum();
                    assert_eq!(table, 1, "{tag}: {}", ended.out);
                }
            }
        }
    }
}

/// §1: an item of another class refuses the reader: here an assertion that the image breaks.
#[test]
fn wp990_a_row_of_another_class_stays_refused() {
    let says = "constexpr int L = CALL_F(1); static_assert(L == 1, \"\");\n\
                int says() { report(STR(legacy::U)); return 0; }";
    for standard in STANDARDS {
        for program in PROGRAMS {
            for of in MODES {
                let ended = program.run(standard, ("class", says), mode(of));
                let items = all_items(&ended);
                assert_eq!(items, [["spelling", "sema_static_assert_requirement_failed_msg"]]);
                assert_eq!(spelled(&ended).0, [0, 0], "{}", ended.out);
                assert!(overruled(&ended).is_empty(), "{}", ended.out);
            }
        }
    }
}

/// §1: without a digest, and in an open world, nothing is accepted for its texts, and nothing
/// is said of one.
#[test]
fn wp990_without_the_digest_or_the_closed_world_nothing_changes() {
    let [asserts, directive] = PROGRAMS;
    for standard in STANDARDS {
        for says in [LITERAL, NAMED] {
            for off in [&[][..], &["--outcome-digest", "off"]] {
                for program in [asserts, directive] {
                    let ended = program.run(standard, says, mode(off));
                    let items = all_items(&ended);
                    for kind in program.kinds() {
                        assert!(items.contains(&kind), "{items:?}");
                    }
                    for word in ["outcome digest", "digest:", "spelled", "overrul"] {
                        assert!(!ended.out.contains(word), "{}", ended.out);
                    }
                }
            }
            for of in [FIRST, ONLY] {
                for program in [asserts, directive] {
                    let ended = program.run(standard, says, mode(&[of[0], of[1], OPEN_WORLD]));
                    let items = all_items(&ended);
                    for kind in program.kinds() {
                        assert!(items.contains(&kind), "{items:?}");
                    }
                    for key in ["accepted_spelled_text", "overruled_records"] {
                        assert!(get_field(&ended.ran.summary, key).is_none(), "{}", ended.out);
                    }
                }
            }
        }
    }
}

/// §2: one reader is accepted so and the other is refused: nothing is published. The list has
/// the other alone, and the summary names both.
#[test]
fn wp990_an_accepted_reader_beside_a_refused_one() {
    let other = "#include \"dep/dep.h\"
namespace legacy { struct V { int n; }; int other() { return SIZE(legacy::V); } }\n";
    for standard in STANDARDS {
        for program in PROGRAMS {
            for of in MODES {
                let of = Of { more: &[("n.cpp", other)], ..mode(of) };
                let ended = program.run(standard, LITERAL, of);
                assert_eq!(all_items(&ended), [["proof", "Changed"]], "{}", ended.out);
                let list = ended.conflicts.as_ref().unwrap();
                let readers = get_field(&rows(list, "items")[0], "readers").unwrap();
                assert!(get_str(readers, "witness").unwrap().ends_with("n.cpp"), "{readers:?}");
                assert_eq!(spelled(&ended), ([1, 1], vec![["m.cpp", "legacy::says()", "m.cpp"]]));
                let [(main, told)] = &overruled(&ended)[..] else { panic!("{}", ended.out) };
                let wanted = program.with(LITERAL);
                assert_eq!((*main, told.iter().eq(&wanted)), ("m.cpp", true), "{told:?}");
                assert_eq!(PARTS.map(|key| ended.count(key).unwrap()), [1, 0, 0, 1]);
                for key in PARTS {
                    assert_eq!(get_u64(list, key), ended.count(key), "{key}");
                }
                let readers = get_field(list, "readers").unwrap();
                assert_eq!(["accepted", "refused"].map(|key| get_u64(readers, key)), [Some(1); 2]);
                let control = wp463_ladders::report(&ended.ran.summary).get("judged_control");
                let held = rows(control.unwrap().get("unpublished").unwrap(), "readers").iter();
                let held: Vec<_> = held.map(|of| get_str(of, "main").unwrap()).collect();
                assert!(matches!(held[..], [main] if main.ends_with("n.cpp")), "{held:?}");
            }
        }
    }
}

/// §1: with `first` and with the cross-check the reader's own compiler has to agree. One that
/// reads the image otherwise refuses it, and with `only` it is not asked.
#[test]
fn wp990_a_compiler_that_does_not_agree_refuses() {
    let says = (LITERAL.0, &*LITERAL.1.replace("return 0;", "return VALUE - 7;"));
    let says = (says.0, &*format!("#ifndef VALUE\n#define VALUE 7\n#endif\n{}", says.1));
    let tools = test_root("wp990-compilers");
    let another = Compiler { path: clang_for_images(&tools, "-DVALUE=8").into(), ..clang() };
    for program in PROGRAMS {
        for of in MODES {
            let ended = program.run(STANDARD, says, Of { compiler: Some(&another), ..mode(of) });
            if of == ONLY {
                assert_eq!((ended.code, spelled(&ended).0), (0, [1, 1]), "{}", ended.out);
                continue;
            }
            for kind in program.kinds() {
                assert!(all_items(&ended).contains(&kind), "{}", ended.out);
            }
            assert_eq!(spelled(&ended).0, [0, 0], "{}", ended.out);
            assert!(overruled(&ended).is_empty(), "{}", ended.out);
        }
    }
}

/// §3, the limit of WP-982 §3 beside findings: a comparison of the text that the compiler
/// computes itself is another value in the image. `only` asks no compiler, and accepts the
/// reader and lists it. A compiler that is asked refuses it.
#[test]
fn wp990_known_limit_a_comparison_of_the_text_that_the_compiler_computes() {
    let says = "int says() { return __builtin_strcmp(STR(legacy::U), \"legacy::U\") != 0; }";
    for standard in STANDARDS {
        for program in PROGRAMS {
            for of in MODES {
                let ended = program.run(standard, ("compares", says), mode(of));
                if of == ONLY {
                    published(&ended, &clang(), standard, [0, 1]);
                    over_records(&ended, program.rows, "spelled_text 1 readers / 1 rows");
                    continue;
                }
                let items = all_items(&ended);
                for kind in program.kinds() {
                    assert!(items.contains(&kind), "{items:?}");
                }
                assert_eq!(spelled(&ended).0, [0, 0], "{}", ended.out);
                assert!(overruled(&ended).is_empty(), "{}", ended.out);
            }
        }
    }
}

/// §2: a reader that the line accepts beside findings is told with its rows, and counted as
/// accepted on the front end's reading, also where another reader holds the image back
/// (WP-984 §3). Verify cannot decide the first program and refuses the second.
#[test]
fn wp984_a_reader_of_the_line_beside_findings_is_told_in_a_held_image() {
    for program in PROGRAMS {
        let more = &[("n.cpp", wp984::COLUMN)];
        let of = Of { policy: LINE, more, ..mode(&ONLY) };
        let ended = program.run("c++20", ("held", NAMED.1), of);
        assert_eq!((ended.code, &*ended.ran.patch), (1, ""), "{}", ended.out);
        let [(main, told)] = &overruled(&ended)[..] else { panic!("{}", ended.out) };
        assert_eq!((*main, told.iter().eq(program.rows)), ("m.cpp", true), "{told:?}");
        assert_eq!(ended.count("decided_by_digest_over_records"), Some(1), "{}", ended.out);
        assert_eq!(ended.count("front_end_reading_only"), Some(1), "{}", ended.out);
    }
}

/// WP-992 §3: the text is accepted beside the findings, so no reader refuses the image, but
/// the plan was made without a unit of another file. The run has the list with that unit, and
/// writes nothing.
#[test]
fn wp990_a_reader_accepted_over_the_records_does_not_hide_a_plan_gap() {
    let unplaced = UNPLACED.replace("int main()", "int h()");
    let dep = format!("{TEXTS}{PART}");
    let main = DIRECTIVE.replace("SAYS", SPELLED.1);
    let more = [("u.cpp", &*unplaced)];
    let files = [&[("m.cpp", &*main), ("dep/dep.h", &*dep)][..], &more].concat();
    for of in MODES {
        let run = Run { tag: "wp990-plan-gap", dep: &dep, main: &main, policy: "", more: &more };
        let ended = run.run(STANDARD, of);
        assert_eq!(all_items(&ended), [["plan", "unit_unknown"]], "{}", ended.out);
        assert_eq!(get_str(&ended.ran.summary, "stop_reason"), Some("conflicts"));
        assert!(first_line(&ended).starts_with("plan gaps 1: "), "{}", ended.out);
        let [(main, _)] = &overruled(&ended)[..] else { panic!("{}", ended.out) };
        assert_eq!(*main, "m.cpp");
        let readers = get_field(ended.conflicts.as_ref().unwrap(), "readers").unwrap();
        assert_eq!(["total", "accepted"].map(|key| get_u64(readers, key)), [Some(2); 2]);
        for (file, text) in &files {
            assert_eq!(fs::read_to_string(ended.ran.root.join("src").join(file)).unwrap(), *text);
        }
        for file in ["final.patch", "vfs.json"] {
            assert!(!ended.ran.root.join(file).exists(), "{file}: {}", ended.out);
        }
    }
}
