//! WP-982, `spec/landed/migrate/WP-982.md`: a reader in which only strings differ that the
//! preprocessor made from an edited name is accepted without a line, and each row is told.
//! The programs are reduced from real code. The compiler of the commands is the clang of
//! the tests, where a test does not say another one.
use super::super::emitted_images::gccs;
use super::super::wp463_ladders;
use super::*;

pub(super) const STANDARDS: [&str; 2] = ["c++17", "gnu++23"];
pub(super) const MODES: [&[&str]; 3] = [&FIRST, &ONLY, &["--outcome-digest", "only", CROSS]];
pub(super) const LINE: &str = "waive-class name-text \"names in the log only\"\n";

/// One literal has two stringized pieces, and goes on as a string of the run.
const THROWS: &str = "#pragma once
namespace legacy::vend { struct Missing {}; }
inline void report(const char *) {}
#define CHECK_THROWS_AS(stmt, exc) \\
  do { bool caught = false; try { stmt; } catch (exc const &) { caught = true; } \\
    if (!caught) { report(\"Expected: \" #stmt \" throws \" #exc \".\"); } } while (false)
#define SIZE(x) ((void)sizeof(x), sizeof(#x))\n";
const CHECKS: &str = "#include \"dep/dep.h\"
namespace legacy::proj {
void boom() { throw vend::Missing(); }
int run() { CHECK_THROWS_AS(boom(), vend::Missing); return 0; }
}
int main() { return legacy::proj::run(); }\n";
const ROW: &str = "legacy::proj::run()";

pub(super) struct Run<'a> {
    pub tag: &'a str,
    pub dep: &'a str,
    pub main: &'a str,
    pub policy: &'static str,
    pub more: &'a [(&'static str, &'a str)],
}

impl Run<'_> {
    pub fn by(&self, compiler: &Compiler, standard: &str, options: &[&str]) -> Ended {
        let files = [&[("m.cpp", self.main), ("dep/dep.h", self.dep)], self.more].concat();
        let steps = if self.policy.is_empty() { "" } else { "-line" };
        let tag = format!("wp982-{}{steps}", self.tag);
        let case = Case::with_policy(&tag, self.policy, &files);
        let mode = options.concat().replace([' ', '-'], "");
        let tools = test_root(&format!("{tag}-{}-{standard}-{mode}", compiler.name));
        let rounds = tools.join("rounds");
        let own = ["--rounds-dir", rounds.to_str().unwrap()];
        let judged = if options.contains(&OPEN_WORLD) { &JUDGED[..1] } else { &JUDGED[..] };
        let options = options.iter().copied().filter(|option| *option != OPEN_WORLD);
        let options: Vec<_> = judged.iter().copied().chain(options).chain(own).collect();
        let (code, _, ran) = case.run_beside(compiler, standard, &options, "\"-c\"", &[]);
        let out = fs::read_to_string(ran.root.join("stdout")).unwrap();
        let conflicts = fs::read(rounds.join("conflicts.json")).ok();
        let conflicts = conflicts.map(|list| json::parse(&list).unwrap());
        Ended { code, ran, out, conflicts, tools }
    }

    pub fn run(&self, standard: &str, options: &[&str]) -> Ended {
        self.by(&clang(), standard, options)
    }
}

const fn checks(tag: &str) -> Run<'_> {
    Run { tag, dep: THROWS, main: CHECKS, policy: "", more: &[] }
}

/// The image is published. The program returns `values` before and after.
pub(super) fn published(ended: &Ended, compiler: &Compiler, standard: &str, values: [i32; 2]) {
    assert_eq!(ended.code, 0, "{}: {}", ended.ran.at, ended.out);
    assert!(ended.conflicts.is_none(), "{}", ended.ran.at);
    moved(&ended.ran, compiler, standard, values);
}

/// Nothing is published. Class and kind of each item.
pub(super) fn items(ended: &Ended) -> Vec<[&str; 2]> {
    assert_eq!((ended.code, &*ended.ran.patch), (1, ""), "{}: {}", ended.ran.at, ended.out);
    let mut items: Vec<_> =
        rows(ended.conflicts.as_ref().unwrap(), "items").iter().map(what).collect();
    items.sort_unstable();
    items
}

/// Readers and rows of a field of the summary, with the main file, the name and the file of
/// each row.
pub(super) fn told<'a>(ended: &'a Ended, key: &str) -> ([u64; 2], Vec<[&'a str; 3]>) {
    let of = get_field(&ended.ran.summary, key).unwrap_or_else(|| panic!("{key}: {}", ended.out));
    let last = |path: &'a str| path.rsplit('/').next().unwrap();
    let row = |row: &'a Value| {
        assert!(get_u64(row, "offset").is_some());
        let [reader, name, file] = ["reader", "name", "file"].map(|key| get_str(row, key).unwrap());
        [last(reader), name, last(file)]
    };
    let counts = ["readers", "rows"].map(|key| get_u64(of, key).unwrap());
    (counts, rows(of, "items").iter().map(row).collect())
}

pub(super) fn spelled(ended: &Ended) -> ([u64; 2], Vec<[&str; 3]>) {
    told(ended, "accepted_spelled_text")
}

pub(super) fn first_line(ended: &Ended) -> &str {
    ended.out.lines().next().unwrap()
}

/// §1, §2: published without a steps file, and the output and the summary name the row.
/// The compiler says with `first` that strings differ alone.
#[test]
fn wp982_a_stringized_name_is_accepted_and_told() {
    let gccs = gccs("wp982_a_stringized_name_is_accepted_and_told");
    for compiler in gccs.into_iter().chain([clang()]) {
        for standard in STANDARDS {
            for mode in MODES {
                let ended = checks("told").by(&compiler, standard, mode);
                published(&ended, &compiler, standard, [0, 0]);
                assert_eq!(ended.table("refused", "equal_in_core"), 1, "{}", ended.out);
                assert_eq!(spelled(&ended), ([1, 1], vec![["m.cpp", ROW, "m.cpp"]]));
                let first = first_line(&ended);
                let counts = ", waived 0, records_overruled 1, spelled_text 1 readers / 1 rows";
                assert!(first.contains(counts), "{first}");
                let line = format!("\nspelled text of {ROW} at ");
                assert!(ended.out.contains(&line), "{}", ended.out);
                assert!(!ended.out.contains("name_text"), "{}", ended.out);
                assert_eq!(ended.count("not_decided"), Some(0), "{}", ended.out);
                let over = ended.count("decided_by_digest_over_records");
                assert_eq!(over, Some(1), "{}", ended.out);
                let alone = u64::from(mode == ONLY);
                assert_eq!(ended.count("front_end_reading_only"), Some(alone), "{}", ended.out);
            }
        }
    }
}

/// §1: without a digest, in an open world and with rows that are held the reader is
/// refused for the rows of verify, and no word is said of the rule.
#[test]
fn wp982_without_the_digest_or_the_closed_world_nothing_is_accepted() {
    for standard in STANDARDS {
        for options in [&[][..], &["--outcome-digest", "off"]] {
            let ended = checks("off").run(standard, options);
            assert_eq!(items(&ended), [["proof", "Changed"]], "{}", ended.out);
            for word in ["outcome digest", "digest:", "spelled"] {
                assert!(!ended.out.contains(word), "{}", ended.out);
            }
            assert!(get_field(&ended.ran.summary, "accepted_spelled_text").is_none());
        }
        for mode in [FIRST, ONLY] {
            for held in [OPEN_WORLD, "--hold-unseen-rows"] {
                let ended = checks("held").run(standard, &[&mode[..], &[held]].concat());
                assert_eq!(items(&ended), [["proof", "Changed"]], "{}", ended.out);
                let told = get_field(&ended.ran.summary, "accepted_spelled_text");
                assert_eq!(told.map(|of| get_u64(of, "readers")), {
                    (held != OPEN_WORLD).then_some(Some(0))
                });
            }
        }
    }
}

/// §1: a value that the compiler computes from the text is code, and refuses the reader:
/// the argument of a template, a size, a bound, a constant.
#[test]
fn wp982_a_value_of_the_text_is_code_and_stays_refused() {
    let macros = "#pragma once
struct Msg { int n = 0; template <class T> Msg &operator<<(const T &) { n += sizeof(T); return *this; } };
constexpr int len(const char *s) { int n = 0; while (s[n]) ++n; return n; }
#define SAYS(m, x) ((void)sizeof(x), m << \"expected: \" #x)
#define SIZE(x) ((void)sizeof(x), sizeof(#x))
#define LENGTH(x) ((void)sizeof(x), len(#x))\n";
    let changed = ["proof", "Changed"];
    let derived = ["proof", "DerivedChanged"];
    let cases: [(&str, &str, &[[&str; 2]]); 4] = [
        ("argument", "int run() { Msg m; SAYS(m, legacy::T); return m.n; }", &[changed]),
        ("size", "int run() { return SIZE(legacy::T); }", &[changed]),
        ("bound", "int run() { int a[SIZE(legacy::T)] = {1}; return a[0]; }", &[changed]),
        ("constant", "constexpr int L = LENGTH(legacy::T); int run() { return L; }", &[derived]),
    ];
    for (tag, run, wanted) in cases {
        let main = format!(
            "#include \"dep/dep.h\"\nnamespace legacy {{ struct T {{ int n; }}; {run} }}\n\
             int main() {{ return legacy::run() == 0; }}\n"
        );
        for standard in STANDARDS {
            for mode in MODES {
                let program = Run { tag, dep: macros, main: &main, policy: "", more: &[] };
                let ended = program.run(standard, mode);
                let items = items(&ended);
                for item in wanted {
                    assert!(items.contains(item), "{tag}: {items:?}");
                }
                assert_eq!(spelled(&ended), ([0, 0], vec![]), "{tag}");
                let table = ["accepted", "refused", "undecided"];
                let table: u64 = table.iter().map(|of| ended.table(of, "different")).sum();
                assert_eq!(table, 1, "{tag}: {}", ended.out);
            }
        }
    }
}

/// §1: the digest finds a spelled text alone, and the command's compiler finds other code:
/// it has another macro for the image. With `only` it is not asked. One that fails says
/// nothing for the reader.
#[test]
fn wp982_a_compiler_that_does_not_agree_refuses() {
    let main =
        CHECKS.replace("return legacy::proj::run();", "return legacy::proj::run() + VALUE - 7;");
    let main = format!("#ifndef VALUE\n#define VALUE 7\n#endif\n{main}");
    let program = Run { main: &main, ..checks("differs") };
    let tools = test_root("wp982-compilers");
    let of = |path: String| Compiler { path: path.into(), ..clang() };
    let another = of(clang_for_images(&tools, "-DVALUE=8"));
    let fails = of(failing(&tools).display().to_string());
    for (compiler, tag) in [(&another, "other"), (&fails, "fails")] {
        let program = Run { tag, ..program };
        for mode in [MODES[0], MODES[2]] {
            let ended = program.by(compiler, STANDARD, mode);
            assert!(!items(&ended).is_empty(), "{}", ended.out);
            assert_eq!(spelled(&ended).0, [0, 0], "{}", ended.out);
        }
        let ended = program.by(compiler, STANDARD, &ONLY);
        assert_eq!((ended.code, spelled(&ended).0), (0, [1, 1]), "{}", ended.out);
    }
}

/// §1: a text of a name in the reader asks for the line, in a row of its own or in one with
/// both. With the line each class counts the rows that have it.
#[test]
fn wp982_beside_a_text_of_a_name_the_line_is_needed() {
    let dep =
        format!("{THROWS}template <class T> const char *who() {{ return __PRETTY_FUNCTION__; }}\n");
    let two = CHECKS.replace(
        "int run()",
        "struct T {};\nint name() { report(who<T>()); return 0; }\nint run()",
    );
    let one = CHECKS.replace("return 0;", "report(__PRETTY_FUNCTION__); return 0;");
    let who = "who<legacy::proj::T>()";
    for (tag, main, named) in [("two-rows", two, who), ("one-row", one, ROW)] {
        for standard in STANDARDS {
            for mode in MODES {
                let mut run = Run { tag, dep: &dep, main: &main, policy: "", more: &[] };
                let ended = run.run(standard, mode);
                assert_eq!(items(&ended), [["change/name_text", "name_text"]], "{}", ended.out);
                assert_eq!(spelled(&ended).0, [0, 0], "{}", ended.out);
                run.policy = LINE;
                let ended = run.run(standard, mode);
                published(&ended, &clang(), standard, [0, 0]);
                let first = first_line(&ended);
                let counts =
                    ", waived_name_text 1 readers / 1 rows, spelled_text 1 readers / 1 rows";
                assert!(first.contains(counts), "{first}");
                assert_eq!(spelled(&ended), ([1, 1], vec![["m.cpp", ROW, "m.cpp"]]));
                let (counts, rows) = told(&ended, "waived_name_text");
                assert_eq!((counts, rows.len()), ([1, 1], 1));
                assert_eq!(rows[0][1], named);
            }
        }
    }
}

/// One reader is accepted by the rule and the other is refused: nothing is published. The
/// list has the other alone, and the summary names the accepted one.
#[test]
fn wp982_an_accepted_reader_beside_a_refused_one() {
    let other = "#include \"dep/dep.h\"
namespace legacy { struct U { int n; }; int other() { return SIZE(legacy::U); } }\n";
    let program = Run { more: &[("n.cpp", other)], ..checks("beside") };
    for standard in STANDARDS {
        for mode in MODES {
            let ended = program.run(standard, mode);
            assert_eq!(items(&ended), [["proof", "Changed"]], "{}", ended.out);
            let list = ended.conflicts.as_ref().unwrap();
            let readers = get_field(&rows(list, "items")[0], "readers").unwrap();
            assert!(get_str(readers, "witness").unwrap().ends_with("n.cpp"), "{readers:?}");
            assert_eq!(spelled(&ended), ([1, 1], vec![["m.cpp", ROW, "m.cpp"]]));
            let readers = get_field(list, "readers").unwrap();
            assert_eq!(["accepted", "refused"].map(|key| get_u64(readers, key)), [Some(1); 2]);
            // Nor does the trace say that the accepted one holds the image back.
            let control = wp463_ladders::report(&ended.ran.summary).get("judged_control").unwrap();
            let held = rows(control.get("unpublished").unwrap(), "readers").iter();
            let held: Vec<_> = held.map(|of| get_str(of, "main").unwrap()).collect();
            assert!(matches!(held[..], [main] if main.ends_with("n.cpp")), "{held:?}");
        }
    }
}

const STR: &str = "#pragma once
#include <cstring>
#define STR(x) (sizeof(x) ? #x : \"\")
inline int is_new(const char *s) { return s[0] == 'a'; }\n";

fn reads(what: &str) -> String {
    format!(
        "#include \"dep/dep.h\"\nnamespace legacy {{ struct T {{ int n; }};\n\
         int run() {{ return {what}; }} }}\nint main() {{ return legacy::run(); }}\n"
    )
}

/// §3, the known limit: the text is another one in the image, as it would be after an edit
/// by hand, and a program that reads it at run time does something else. That is what the
/// rule accepts, and what the list is for. Only a compiler that computes the comparison
/// itself makes other code of it: `first` asks it, and refuses the reader then.
#[test]
fn wp982_known_limit_a_program_that_reads_its_stringized_text() {
    let main = reads("std::strcmp(STR(legacy::T), \"legacy::T\") != 0");
    let compared = Run { tag: "strcmp", dep: STR, main: &main, policy: "", more: &[] };
    let main = reads("is_new(STR(legacy::T))");
    let called = Run { tag: "called", main: &main, ..compared };
    let row = vec![["m.cpp", "legacy::run()", "m.cpp"]];
    for standard in STANDARDS {
        for program in [&compared, &called] {
            let ended = program.run(standard, &ONLY);
            published(&ended, &clang(), standard, [0, 1]);
            assert_eq!(spelled(&ended), ([1, 1], row.clone()));
        }
        let ended = compared.run(standard, &FIRST);
        assert_eq!(items(&ended), [["proof", "compiled"]], "{}", ended.out);
        // Verify accepts this one, and the compiler finds that a string differs alone. So
        // it is published without the rule, and is in the list all the same (§2).
        let ended = called.run(standard, &FIRST);
        published(&ended, &clang(), standard, [0, 1]);
        assert_eq!(spelled(&ended), ([1, 1], row.clone()), "{}", ended.out);
        assert!(ended.out.contains("accepted 1 changed text(s) "), "{}", ended.out);
    }
}

/// §2: the list has every reader in which such a text changed, whatever accepted it, and
/// the first line counts the same.
#[test]
fn wp982_every_accepted_reader_with_a_changed_text_is_told() {
    let unit = |ty: &str, run: &str| {
        format!(
            "#include \"dep/dep.h\"\nnamespace legacy {{ struct {ty} {{ int n; }};\n\
             int {run}() {{ report(STR(legacy::{ty})); return 0; }} }}\n"
        )
    };
    let dep = "#pragma once\n#define STR(x) (sizeof(x) ? #x : \"\")\n\
               inline void report(const char *) {}\n";
    let main = format!("{}int main() {{ return legacy::one(); }}\n", unit("T1", "one"));
    let more = [("n.cpp", &*unit("T2", "two"))];
    let program = Run { tag: "two-units", dep, main: &main, policy: "", more: &more };
    for standard in STANDARDS {
        for mode in MODES {
            let ended = program.run(standard, mode);
            assert_eq!(ended.code, 0, "{}", ended.out);
            let rows =
                vec![["m.cpp", "legacy::one()", "m.cpp"], ["n.cpp", "legacy::two()", "n.cpp"]];
            // The readers come in the order of their ids, which hold paths.
            let (counts, mut of) = spelled(&ended);
            of.sort_unstable();
            assert_eq!((counts, of), ([2, 2], rows), "{}", ended.out);
            let first = first_line(&ended);
            assert!(first.contains(", spelled_text 2 readers / 2 rows"), "{first}");
        }
    }
}

const WHO: &str = "#pragma once
#define STR(x) (sizeof(x) ? #x : \"\")
inline int is_new(const char *s) { return s[0] == 'a'; }
inline void report(const char *) {}
template <class T> const char *who() { return __PRETTY_FUNCTION__; }\n";

/// §1: an open world bars a reader that verify accepts too, from the rule and from the
/// line. With `first` the compiler accepts the spelled text of such a one without either,
/// as it did before this rule.
#[test]
fn wp982_an_open_world_bars_a_reader_that_verify_accepts() {
    let text = reads("is_new(STR(legacy::T))");
    let text = Run { tag: "open-text", dep: WHO, main: &text, policy: "", more: &[] };
    let name = reads("(report(who<legacy::T>()), 0)");
    let name = Run { tag: "open-name", main: &name, policy: LINE, ..text };
    let different = ["proof", "digest_different"];
    for standard in STANDARDS {
        for mode in MODES {
            // The closed world is what each of them lacks.
            published(&text.run(standard, mode), &clang(), standard, [0, 1]);
            published(&name.run(standard, mode), &clang(), standard, [0, 0]);

            let open = [mode, &[OPEN_WORLD]].concat();
            let ended = text.run(standard, &open);
            assert!(get_field(&ended.ran.summary, "accepted_spelled_text").is_none());
            assert!(!first_line(&ended).contains("spelled_text"), "{}", ended.out);
            if mode == FIRST {
                published(&ended, &clang(), standard, [0, 1]);
                assert!(ended.out.contains("accepted 1 changed text(s) "), "{}", ended.out);
            } else {
                assert_eq!(items(&ended), [different], "{}", ended.out);
            }
            let ended = name.run(standard, &open);
            let wanted = if mode == FIRST { ["proof", "compiled"] } else { different };
            assert_eq!(items(&ended), [wanted], "{}", ended.out);
            assert!(get_field(&ended.ran.summary, "waived_name_text").is_none(), "{}", ended.out);
        }
    }
}

/// One reader is accepted by the rule and another by the line: the image is published, and
/// each is counted where it belongs.
#[test]
fn wp982_the_rule_and_the_line_accept_one_reader_each() {
    let types = "#pragma once\nnamespace legacy { struct T { int n; }; }\n";
    let main = "#include \"dep/dep.h\"\n#include \"t.h\"
namespace legacy { int names(); int texts() { report(STR(legacy::T)); return 0; } }
int main() { return legacy::texts() + legacy::names(); }\n";
    let names = "#include \"dep/dep.h\"\n#include \"t.h\"
namespace legacy { int names() { report(who<T>()); return 0; } }\n";
    let more = [("t.h", types), ("n.cpp", names)];
    let program = Run { tag: "one-each", dep: WHO, main, policy: LINE, more: &more };
    for standard in STANDARDS {
        for mode in MODES {
            let ended = program.run(standard, mode);
            assert_eq!(ended.code, 0, "{}", ended.out);
            let text = vec![["m.cpp", "legacy::texts()", "m.cpp"]];
            assert_eq!(spelled(&ended), ([1, 1], text), "{}", ended.out);
            let name = vec![["n.cpp", "who<legacy::T>()", "dep.h"]];
            assert_eq!(told(&ended, "waived_name_text"), ([1, 1], name), "{}", ended.out);
        }
    }
}

/// §1: with the cross-check the rule accepts nobody whom the check does not confirm, as
/// where the command was not compiled. With `only` alone nobody is asked.
#[test]
fn wp982_the_rule_accepts_nobody_whom_the_cross_check_does_not_confirm() {
    let case = Case::new("wp982-unconfirmed", &[("m.cpp", CHECKS), ("dep/dep.h", THROWS)]);
    for mode in [FIRST, ONLY] {
        let ended = not_compiled("spelled", &case, &[&mode[..], &[CROSS]].concat());
        assert_eq!(items(&ended), [["proof", "Changed"]], "{}", ended.out);
        assert_eq!(spelled(&ended).0, [0, 0], "{}", ended.out);
    }
    let alone = not_compiled("spelled-alone", &case, &ONLY);
    assert_eq!((alone.code, spelled(&alone).0), (0, [1, 1]), "{}", alone.out);
}
