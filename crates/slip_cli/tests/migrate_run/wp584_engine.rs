//! WP-584. Where a run of the judged control ends: at the gate that it shares
//! with the ladder loop, at a rejected reader, or with the image that the
//! ladder loop publishes too. Every program runs as C++23.
use super::built::{gcc, judged_texts, with_linker};
use super::one_pass::by_digest;
use super::wp438_judge::{run_configured, run_with_standard};
use super::wp463_ladders::{report, rows};
use super::wp571_split::{LADDERS, Run, migrate_at, migrate_limited, migrate_within};
use super::wp584_compilers::code_at;
use super::wp584_operators::write_image;
use super::wp636_stays::{
    Then, answered, bounded, causes, first_answer, first_answer_of, parts, same_value, stays,
};
use super::wp820_holds::states;
use super::*;

const JUDGED: &[&str] = &["--judged-control"];

fn migrate(tag: &str, main: &str, extra: &[(&str, &str)], policy: &str, options: &[&str]) -> Run {
    migrate_at("c++23", tag, main, extra, policy, options, None)
}

fn control(summary: &Value) -> &Value {
    report(summary).get("judged_control").unwrap()
}

/// The file name of each rejected reader, with its rows: the reason, and the
/// file and offset of each site.
type Rejected = Vec<(String, Vec<(String, Vec<(String, u64)>)>)>;

fn name(path: &Value, key: &str) -> String {
    get_str(path, key).unwrap().rsplit('/').next().unwrap().to_owned()
}

fn rejected(summary: &Value) -> Rejected {
    rejected_by(control(summary).get("unpublished").unwrap())
}

fn rejected_by(why: &Value) -> Rejected {
    let mut readers: Vec<_> = rows(why, "readers")
        .iter()
        .map(|reader| {
            let row = |row: &Value| {
                let at = |s: &Value| (name(s, "path"), get_u64(s, "lo").unwrap());
                let sites = rows(row, "sites").iter().map(at).collect();
                (get_str(row, "reason").unwrap().to_owned(), sites)
            };
            let mut listed: Vec<_> = rows(reader, "rows").iter().map(row).collect();
            listed.sort_unstable();
            (name(reader, "main"), listed)
        })
        .collect();
    readers.sort_unstable();
    readers
}

fn main_files(readers: &Rejected) -> Vec<&str> {
    readers.iter().map(|(main, _)| main.as_str()).collect()
}

fn text(run: &Run) -> String {
    fs::read_to_string(run.root.join("stdout")).unwrap()
}

/// The program of `m.cpp` and `b.cpp` returns `sources` before and `image` in
/// the image, built with Clang and with GCC.
fn values(standard: &str, run: &Run, overlay: &str, sources: i32, image: i32) {
    let src = run.root.join("src");
    let changed = write_image(&run.root, overlay);
    for unit in ["m.cpp", "b.cpp"].into_iter().filter(|unit| !changed.join(unit).exists()) {
        fs::copy(src.join(unit), changed.join(unit)).unwrap();
    }
    let gcc = gcc("the overload of a macro site");
    for (dir, value) in [(&src, sources), (&changed, image)] {
        let all = dir.join("all.cpp");
        fs::write(&all, "#include \"m.cpp\"\n#include \"b.cpp\"\n").unwrap();
        for compiler in [oracle::oracle().link()].into_iter().chain(gcc.as_ref().map(with_linker)) {
            assert_eq!(code_at(standard, &run.root, compiler, &all), Some(value), "{standard}");
        }
    }
}

/// `slip verify`, run by hand on the published image.
fn verified(run: &Run) {
    verified_at(&run.root, &run.summary);
}

/// The same for a run with `--declared <root>/declared.decl`.
pub(super) fn verified_at(root: &Path, summary: &Value) {
    let path = |p: PathBuf| p.into_os_string().into_string().unwrap();
    let src = root.join("src");
    let (store, db) = (path(root.join("store")), path(src.join("compile_commands.json")));
    let parse = ["parse", "-j", "1", "--db", &db, "--store", &store, "--owned", &path(src)];
    let (code, out, err) = run_slip_env(&os(&parse), None);
    assert_eq!(code, 0, "{out}\n{err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap();
    let overlay = get_str(summary, "overlay").unwrap();
    let declared = path(root.join("declared.decl"));
    let mut verify = os(&["verify", "--round", "1", "-j", "1", "--plan", plan]);
    verify.extend(os(&["--overlay", overlay, "--store", &store, "--declared", &declared]));
    let (code, out, err) = run_slip_env(&verify, None);
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(out.lines().any(|line| line == "verdict verified"), "{out}\n{err}");
}

const TWO_OVERLOADS: &str = "#pragma once
namespace legacy { inline int pick(int) { return 1; } inline int pick(double) { return 2; } }
#define CALL(x) legacy::pick(x)
";
const CALLS_INT: &str = "#include \"h.h\"\nint g();\nint main() { return CALL(1) * 10 + g(); }\n";

/// Two readers select different overloads at one macro site. The new text is
/// right for each of them, and it is one candidate (WP-610).
#[test]
fn wp584_one_macro_site_that_selects_two_overloads_is_published() {
    let _judge = by_digest();
    let other = "#include \"h.h\"\nint g() { return CALL(1.0); }\n";
    let extra = [("h.h", TWO_OVERLOADS), ("b.cpp", other)];
    for standard in ["c++20", "c++23"] {
        for mode in [JUDGED, LADDERS] {
            let tag = format!("wp584-overloads-{standard}{}", mode.concat());
            let run = migrate_at(standard, &tag, CALLS_INT, &extra, "", mode, None);
            assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
            assert!(run.patch.contains("+#define CALL(x) ::acme::pick(x)\n"), "{}", run.patch);
            assert!(run.side("stayers").is_empty(), "{tag}: {:?}", run.summary);
            assert_eq!(rows(report(&run.summary), "blame").len(), 1, "{tag}");
            if mode == JUDGED {
                let c = control(&run.summary);
                assert_eq!(get_str(c, "stop"), Some("published"), "{c:?}");
                assert_eq!(get_u64(c, "judgments"), Some(1), "{c:?}");
            }
            values(standard, &run, get_str(&run.summary, "overlay").unwrap(), 12, 12);
            verified(&run);
        }
    }
}

/// The same site, but `b.cpp` also reads a header that has a better match in
/// the new namespace. The image would build and return 19. Neither mode
/// publishes it, and the engine rejects that reader.
#[test]
fn wp584_one_macro_site_where_a_reader_gets_another_overload_is_not_published() {
    let _back_out = back_out::back_out();
    let dep = "namespace acme { inline int pick(float) { return 9; } }\n";
    let other = "#include \"dep/d.h\"\n#include \"h.h\"\nint g() { return CALL(1.0f); }\n";
    let extra = [("h.h", TWO_OVERLOADS), ("dep/d.h", dep), ("b.cpp", other)];
    for standard in ["c++20", "c++23"] {
        for mode in [LADDERS, JUDGED] {
            let tag = format!("wp584-other-overload-{standard}{}", mode.concat());
            if mode != JUDGED {
                let run = migrate_at(standard, &tag, CALLS_INT, &extra, "", mode, None);
                assert!(run.patch.is_empty(), "{tag}: {}", run.patch);
                assert_eq!((run.stop(), run.code), ("base_verified", 12), "{tag}");
                continue;
            }
            let then = Then {
                stop: "base_verified",
                stays: &["refuted_name: legacy::pick(double); refuted_name: legacy::pick(int)"],
                value: 12,
            };
            let first = ["b.cpp: finding: Changed"];
            let run = first_answer_of(standard, &first, &then, parts, |rounds, mark| {
                let (tag, rounds) = (format!("{tag}-{mark}"), rounds.to_string());
                let flags = [&*format!("-std={standard}")];
                migrate_limited(&rounds, &flags, &tag, CALLS_INT, &extra, "", mode)
            });
            assert!(run.patch.is_empty(), "{tag}: {}", run.patch);
            let c = control(&run.summary);
            assert_eq!(get_u64(c, "judgments"), Some(1), "{c:?}");
            assert_eq!(main_files(&rejected(&run.summary)), ["b.cpp"], "{c:?}");
            let image = get_str(&rows(report(&run.summary), "blame")[0], "overlay").unwrap();
            values(standard, &run, image, 12, 19);
        }
    }
}

/// At one macro site a reader finds a class and the other a type alias. The
/// new spelling is right for each of them, but only functions of one overload
/// set may differ between the readers of a site. Neither reader is rejected
/// and only the gate holds the image back. The ladder loop asks the same
/// gate, and publishes nothing.
#[test]
fn wp584_limit_one_macro_site_that_names_two_kinds_of_entity_is_not_published() {
    let _back_out = back_out::back_out();
    let header = "#pragma once
namespace legacy {
#ifdef ALT
using Kind = long;
#else
struct Kind { int v; };
#endif
}
#define SIZE int(sizeof(legacy::Kind))
";
    let main = "#include \"h.h\"\nint g();\nint main() { return SIZE * 10 + g(); }\n";
    let other = "#define ALT\n#include \"h.h\"\nint g() { return SIZE; }\n";
    let extra = [("h.h", header), ("b.cpp", other)];
    let run = |tag, mode| migrate(tag, main, &extra, "", mode);
    let judged = migrate_within(1, "wp584-kinds", main, &extra, "", JUDGED, None);
    assert_eq!(judged.code, 48);
    let c = control(&judged.summary);
    assert_eq!((judged.stop(), get_str(c, "stop")), ("gate_rejected", Some("gate_rejected")));
    assert_eq!(get_u64(c, "judgments"), Some(1));
    assert!(judged.patch.is_empty(), "{}", judged.patch);
    assert!(rejected(&judged.summary).is_empty() && rows(c, "failure_readers").is_empty());
    let why = c.get("unpublished").unwrap();
    assert_eq!(why.get("publishable"), Some(&Value::Bool(false)));
    let [issue] = rows(why, "issues") else { panic!("{why:?}") };
    let cause = (get_str(issue, "cause"), get_str(issue, "why"));
    assert_eq!(cause, (Some("spelling"), Some("denotes_other")));
    let text = text(&judged);
    assert!(text.contains("judged control: gate_rejected, 1 judgment(s)\n"), "{text}");
    assert!(text.contains("blocked by spelling denotes_other\n"), "{text}");

    // With more judgments both stay (WP-884), and nothing is left to write.
    let all = run("wp584-kinds-stay", JUDGED);
    assert_eq!((all.stop(), &*all.patch), ("base_verified", ""), "{:?}", all.summary);
    let kept = "refuted_name: legacy::Kind; refuted_name: legacy::Kind";
    assert_eq!(causes(&all.root, &all.summary), [kept]);

    let ladder = run("wp584-kinds-ladders", LADDERS);
    assert!(ladder.patch.is_empty(), "{}", ladder.patch);
}

/// The moved function would become the one that a read-only header declares
/// in the new namespace. Every reader accepts the image.
#[test]
fn wp584_a_merge_with_a_function_that_stays_is_held_back_by_the_gate() {
    let _back_out = back_out::back_out();
    let main = "namespace legacy { int hook(int x) { return x; } }\n";
    let other = "#include \"dep/d.h\"\nint main() { return 0; }\n";
    let extra = [("dep/d.h", "namespace acme { int hook(int); }\n"), ("b.cpp", other)];
    for (tag, mode) in [("wp584-merge", JUDGED), ("wp584-merge-ladders", LADDERS)] {
        let run = migrate(tag, main, &extra, "", mode);
        assert!(run.patch.is_empty(), "{tag}: {}", run.patch);
        if mode == JUDGED {
            // `hook` stays, and nothing is left to write.
            assert_eq!(run.stop(), "base_verified", "{:?}", run.summary);
            let hook = (vec!["legacy::hook(int)"], "ownership_merge", vec![]);
            assert_eq!(stays(&run.summary), [hook]);
            // WP-820 §3: no reader has a row, and the published image clears it.
            let [hold] = rows(control(&run.summary), "holds") else { panic!("{:?}", run.summary) };
            assert!(rows(hold, "origin").is_empty(), "{hold:?}");
            assert_eq!(states(&run.summary), [(2, vec![(2, "cleared")])]);
            let run = migrate_within(1, "wp584-merge-first", main, &extra, "", mode, None);
            assert!(run.patch.is_empty(), "{tag}: {}", run.patch);
            let c = control(&run.summary);
            assert_eq!((run.stop(), get_u64(c, "judgments")), ("gate_rejected", Some(1)));
            assert!(rejected(&run.summary).is_empty(), "{c:?}");
            let [issue] = rows(c.get("unpublished").unwrap(), "issues") else { panic!("{c:?}") };
            assert_eq!(get_str(issue, "cause"), Some("ownership_merge"));
        }
    }
}

/// `b.cpp` is in the database and not in the run, so nothing is known of it.
/// The search does not start.
#[test]
fn wp584_a_run_without_every_reader_judges_nothing() {
    let _back_out = back_out::back_out();
    let root = test_root("wp584-only");
    let main = "namespace legacy { int k() { return 7; } }\nint main() { return legacy::k(); }\n";
    let options = ["--judged-control", "--only", "m.cpp"];
    let summary = run_configured(&root, "", main, "", &[], &options, |db| {
        let out = root.join("out");
        fs::create_dir(&out).unwrap();
        fs::write(out.join("b.cpp"), "int g() { return 0; }\n").unwrap();
        let raw = fs::read_to_string(db).unwrap();
        let src = root.join("src/m.cpp");
        let entry = raw.trim().trim_matches(['[', ']']);
        let other = entry.replace(src.to_str().unwrap(), out.join("b.cpp").to_str().unwrap());
        assert_ne!(entry, other);
        fs::write(db, format!("[{entry},{other}]")).unwrap();
    });
    assert_eq!(get_str(&summary, "stop_reason"), Some("incomplete_verification"));
    let c = control(&summary);
    assert_eq!(get_str(c, "why"), Some("incomplete_verification"));
    assert_eq!(get_u64(c, "judgments"), Some(0));
    assert_eq!(summary.get("overlay"), Some(&Value::Null));
    let text = fs::read_to_string(root.join("stdout")).unwrap();
    assert!(text.contains("no image: incomplete_verification\n"), "{text}");
}

/// On these programs both searches converge. They publish the same bytes, so
/// the gate of each accepts the image of the other.
#[test]
fn wp584_both_searches_publish_the_same_image() {
    let _judge = by_digest();
    let ambiguous = "#include \"h.h\"
namespace other { namespace acme { int k(); } }
using namespace other;
int main() { return legacy::f(1); }
";
    let nested = "#include \"h.h\"
namespace app { namespace acme { int k(); } int go() { return legacy::f(2); } }
int main() { return app::go(); }
";
    let header = "inline int g() { return 0; }
namespace legacy { template <class T> int f(T x) { return x; } }
";
    for (name, main) in [("ambiguous", ambiguous), ("nested", nested)] {
        let [judged, ladder] = [("judged", JUDGED), ("ladders", LADDERS)].map(|(mode, options)| {
            migrate(&format!("wp584-same-{name}-{mode}"), main, &[("h.h", header)], "", options)
        });
        assert!(!judged.patch.is_empty(), "{name}: {:?}", control(&judged.summary));
        assert_eq!(judged.patch, ladder.patch, "{name}");
        assert_eq!(judged.summary.get("sides"), ladder.summary.get("sides"), "{name}");
    }
}

/// Today's output, not wanted behaviour: two directives name the destination.
#[test]
fn wp584_limit_a_directive_may_be_doubled() {
    let _judge = by_digest();
    let main = "namespace legacy { inline int a() { return 1; } }
namespace acme { inline int z() { return 2; } }
using namespace legacy;
using namespace acme;
int main() { return a() * 10 + z(); }
";
    let run = migrate("wp584-doubled-directive", main, &[], "", JUDGED);
    assert_eq!(get_str(control(&run.summary), "stop"), Some("published"));
    let doubled = "+using namespace acme;\n using namespace acme;";
    assert!(run.patch.contains(doubled), "{}", run.patch);
}

/// Two readers want the next spelling of the name in the shared header and a
/// third one cannot read it: after its `C`, `::acme::S` is one name. The
/// trial is refused and leaves nothing behind. The header keeps the control's
/// spelling, the third reader stays accepted, and the step of the other site
/// is still found alone. Each site has two proposals with the text `acme::`,
/// for two entities. Equal texts are one candidate (WP-610), so no judgment is
/// of a text that was judged before.
#[test]
fn wp584_a_step_that_cures_two_readers_and_harms_a_third_is_undone() {
    let _back_out = back_out::back_out();
    let types = "#pragma once
namespace legacy { struct S { int v; }; inline int f() { return 1; } }
struct C { int x; };
";
    let shared = "#include \"s.h\"\ninline int READ(TYPE legacy::S::*) { return 3; }\n";
    let ambiguous = "#include \"s.h\"
namespace other { namespace acme { int k(); } }
using namespace other;
";
    let reader = |name: &str, before: &str, ty: &str| {
        format!(
            "{before}#define TYPE {ty}
#define READ read_{name}
#include \"u.h\"
int {name}() {{ return read_{name}(nullptr); }}
"
        )
    };
    let [a, b, c] = [("a", ambiguous, "int"), ("b", ambiguous, "int"), ("c", "", "C")]
        .map(|r| reader(r.0, r.1, r.2));
    let main = format!(
        "{ambiguous}int a();
int b();
int c();
int main() {{ return legacy::f() * 10 + a() + b() + c(); }}
"
    );
    let extra = [("s.h", types), ("u.h", shared), ("a.cpp", &*a), ("b.cpp", &*b), ("c.cpp", &*c)];
    let first = ["a.cpp", "b.cpp"]
        .map(|main| format!("{main}: diagnostic: reference to 'acme' is ambiguous"));
    let then = Then { stop: "refusal_free", stays: &["refuted_name: legacy::S"], value: 19 };
    let first = [&*first[0], &*first[1]];
    let run = first_answer_of("c++23", &first, &then, parts, |rounds, mark| {
        let tag = format!("wp584-cures-two-{mark}");
        migrate_within(rounds, &tag, &main, &extra, "", JUDGED, None)
    });
    let c = control(&run.summary);
    assert!(run.patch.is_empty(), "{}", run.patch);
    let mut states: Vec<_> =
        rows(c, "units").iter().map(|u| get_str(u, "state").unwrap()).collect();
    states.sort_unstable();
    assert_eq!(states, ["accepted", "refuted"], "{c:?}");
    let sites = [("m.cpp", "return ", "f()"), ("u.h", "TYPE ", "S::*")];
    let texts = [["acme::", "acme::"], ["::acme::", "::acme::"], ["::acme::", "acme::"]];
    assert_eq!(judged_texts(&run.root, c, sites), texts, "{c:?}");
    assert_eq!(main_files(&rejected(&run.summary)), ["a.cpp", "b.cpp"], "{c:?}");
}

/// No image is published. The control has no step left when it rejects the
/// first one, for the rows `first`, and then `kept` stays. The readers that it
/// rejected are returned.
fn ends_without_a_step(
    tag: &str,
    main: &str,
    extra: &[(&str, &str)],
    policy: &str,
    first: &[&str],
    kept: &str,
) -> Rejected {
    let (root, summary) = no_image("40", tag, main, extra, policy);
    ends_as("base_verified", tag, &root, &summary, first, kept)
}

/// A run that has no step left when it rejects the first image, for the rows
/// `first`. Then `kept` stays, and it ends as `stop`. The rejected readers.
fn ends_as(
    stop: &str,
    tag: &str,
    root: &Path,
    summary: &Value,
    first: &[&str],
    kept: &str,
) -> Rejected {
    answered(root, summary, first, stop, &[kept]);
    let pins = stays(summary).iter().map(|stay| stay.0.len() as u64).sum();
    assert_eq!(get_u64(summary, "pins_added"), Some(pins), "{tag}");
    rejected_by(rows(control(summary), "stays")[0].get("unpublished").unwrap())
}

/// Each unit of the sources and of the image compiles, with Clang and with GCC.
fn compiles(root: &Path, overlay: &str) {
    let src = root.join("src");
    let image = write_image(root, overlay);
    let gcc = gcc("the units of an image");
    for unit in fs::read_dir(&src).unwrap().map(|entry| entry.unwrap().file_name()) {
        if Path::new(&unit).extension().is_none_or(|end| end != "cpp") {
            continue;
        }
        let changed = image.join(&unit);
        if !changed.exists() {
            fs::copy(src.join(&unit), &changed).unwrap();
        }
        for file in [src.join(&unit), changed] {
            for mut compiler in
                [oracle::oracle().link()].into_iter().chain(gcc.as_ref().map(with_linker))
            {
                compiler.args(["-std=c++23", "-w", "-fsyntax-only", "-I"]).arg(&src).arg(&file);
                let out = compiler.output().unwrap();
                let said = String::from_utf8_lossy(&out.stderr);
                assert!(out.status.success(), "{compiler:?}: {said}");
            }
        }
    }
}

/// Runs the control, which publishes nothing.
fn no_image(
    rounds: &str,
    tag: &str,
    main: &str,
    extra: &[(&str, &str)],
    policy: &str,
) -> (case_scratch::Scratch, Value) {
    let (root, summary) = generated_image(rounds, tag, main, extra, policy);
    assert!(rows(&summary, "changed_files").is_empty(), "{tag}");
    assert_eq!(fs::read_to_string(root.join("final.patch")).unwrap(), "", "{tag}");
    (root, summary)
}

/// Runs the control. `gen.inc`, if there is one, is made by the build and read-only.
fn generated_image(
    rounds: &str,
    tag: &str,
    main: &str,
    extra: &[(&str, &str)],
    policy: &str,
) -> (case_scratch::Scratch, Value) {
    let root = test_root(tag);
    let generated = root.join("src/gen.inc");
    let read_only = ["--judged-control", "--readonly", generated.to_str().unwrap()];
    let has = extra.iter().any(|(path, _)| *path == "gen.inc");
    let options = if has { &read_only[..] } else { JUDGED };
    let summary = run_with_standard(&root, rounds, main, policy, extra, options, "c++23");
    (root, summary)
}

/// The macro's parameter is the new namespace's name, so its body cannot
/// name it. Only an import of the old spelling helps, which the control
/// does not have. With 26 such headers one reader has a row for each. In one
/// step each function that such a name says stays, and the rest moves (WP-884).
/// The units are no whole program, so no value is checked: they are compiled.
#[test]
fn wp584_a_name_that_needs_an_import_stays() {
    let _back_out = back_out::back_out();
    let header = |i: usize| {
        format!(
            "namespace acme {{ int Name{i}(double); }}
namespace legacy {{ inline int Name{i}(int){{return 1;}} }}
namespace legacy {{ inline int other{i}(){{return 4;}} }}
namespace legacy {{ int extra{i}(); }}
#define USE{i}(acme) legacy::Name{i}(42)
"
        )
    };
    let user = |i: usize| format!("#include \"def{i}.h\"\nint value{i}=USE{i}(arg);\n");
    let harm = "#include \"def0.h\"
int Name0(double); using namespace legacy; int result=Name0(0.4);
";
    let at = |i: usize| {
        let lo = header(i).rfind("legacy::Name").unwrap() as u64;
        ("diagnostic".to_owned(), vec![(format!("def{i}.h"), lo)])
    };
    for n in [1, 26] {
        for (name, third) in [("safe", "#include \"def0.h\"\nint reader();\n"), ("harm", harm)] {
            let mut files: Vec<_> = (0..n).map(|i| (format!("def{i}.h"), header(i))).collect();
            files.push(("third.cpp".into(), third.into()));
            files.push(("alone.cpp".into(), "int alone();\n".into()));
            let mut expected = vec![("m.cpp".to_owned(), vec![at(0)])];
            let lost = "no member named 'Name0' in namespace 'legacy'";
            let mut first = vec![format!("m.cpp: diagnostic: {lost}")];
            if n > 1 {
                let lost = "use of undeclared identifier 'legacy'";
                first.push(format!("others.cpp: diagnostic: {lost} x{}", n - 1));
                files.push(("others.cpp".into(), (1..n).map(user).collect()));
                let mut every: Vec<_> = (1..n).map(at).collect();
                every.sort_unstable();
                expected.push(("others.cpp".into(), every));
            }
            let files: Vec<_> = files.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
            let tag = format!("wp584-imports-{n}-{name}");
            let mut names: Vec<_> =
                (0..n).map(|i| format!("refuted_name: legacy::Name{i}(int)")).collect();
            names.sort_unstable();
            let kept = names.join("; ");
            let first: Vec<_> = first.iter().map(String::as_str).collect();
            let policy = "stay legacy::other0\n";
            let (root, summary) = generated_image("40", &tag, &user(0), &files, policy);
            let left = ends_as("refusal_free", &tag, &root, &summary, &first, &kept);
            assert_eq!(left, expected, "{tag}");
            let census = get_field(&summary, "stayer_census").unwrap();
            assert_eq!(get_u64(census, "movers"), Some(2 * n as u64 - 1), "{tag}: {census:?}");
            compiles(&root, get_str(&summary, "overlay").unwrap());
        }
    }
}

/// A directive that every image keeps.
const OPEN: (&str, &str) = ("dep/open.h", "using namespace legacy;\n");
const GENERATED: &str = "static A g(C &c) { return A(); }
B sub::f(C &c) { A a; return B(); }
";

/// A generated file finds its names through a directive that no run edits. Only a
/// second directive would let it parse. What it names stays.
#[test]
fn wp584_what_a_generated_file_with_two_directives_names_stays() {
    let _back_out = back_out::back_out();
    let first = [
        "m.cpp: diagnostic: unknown type name 'A' x2",
        "m.cpp: diagnostic: unknown type name 'B'",
        "m.cpp: diagnostic: unknown type name 'C' x2",
        "m.cpp: diagnostic: use of undeclared identifier 'A'",
        "m.cpp: diagnostic: use of undeclared identifier 'B'",
    ];
    // `sub::f` is not in the list: the file declares it, so it stays from the start.
    let kept = "diagnostic: unknown type name 'A': all that m.cpp reads: \
                legacy::A; legacy::B; legacy::C";
    let policy = "stay legacy::spare\n";
    let header = "namespace acme { int x; }
namespace legacy { int spare(){return 2;} }
namespace legacy { struct A {}; struct B {}; struct C {}; namespace sub { B f(C &); } }
#include \"dep/open.h\"
";
    let main = "#include \"def.h\"\n#include \"gen.inc\"\nusing namespace acme;\n";
    let harm = "#include \"def.h\"\nint x; int y=x;\n";
    for (tag, other) in [("safe", "#include \"def.h\"\n"), ("harm", harm)] {
        let extra = [("def.h", header), ("b.cpp", other), ("gen.inc", GENERATED), OPEN];
        let tag = format!("wp584-pair-{tag}");
        let left = ends_without_a_step(&tag, main, &extra, policy, &first, kept);
        assert_eq!(main_files(&left), ["m.cpp"], "{tag}: {left:?}");
        assert!(left[0].1.iter().all(|(why, _)| why == "diagnostic"), "{left:?}");
    }

    // The same, where the second directive would also change the function
    // that an instantiated template calls.
    let header = "namespace foreign { int choose(double); }
namespace acme { int choose(int); }
namespace acme { int x; }
namespace legacy { inline int spare(){ return 2; } }
namespace legacy { struct A {}; struct B {}; struct C {}; namespace sub { B f(C &); } }
";
    let main = "#include \"t.h\"
using namespace foreign;
#include \"dep/open.h\"
template<class T> int use(T t) { return choose(t); }
int unrelated = use(short{1});
#include \"gen.inc\"
using namespace acme;
";
    let extra = [("t.h", header), ("gen.inc", GENERATED), ("b.cpp", "#include \"t.h\"\n"), OPEN];
    let left = ends_without_a_step("wp584-instantiation", main, &extra, policy, &first, kept);
    assert_eq!(main_files(&left), ["m.cpp"], "{left:?}");
}

/// The same programs where the run can edit the directive (WP-1088). The first image
/// names both parts, and the generated file is read. In `harm` that makes `x` ambiguous,
/// and the second image writes `::x`. In the last program it would change the function
/// that a template calls, for which the search has no text: nothing is published.
#[test]
fn wp1088_a_generated_file_is_read_through_both_parts() {
    let policy = "stay legacy::spare\n";
    let header = "namespace acme { int x; }
namespace legacy { int spare(){return 2;} }
namespace legacy { struct A {}; struct B {}; struct C {}; namespace sub { B f(C &); } }
using namespace legacy;
";
    let both = "+using namespace legacy; using namespace ::acme;\n";
    let main = "#include \"def.h\"\n#include \"gen.inc\"\nusing namespace acme;\n";
    let harm = "#include \"def.h\"\nint x; int y=x;\n";
    for (tag, other, judgments) in [("safe", "#include \"def.h\"\n", 1), ("harm", harm, 2)] {
        let _judge = by_digest();
        let extra = [("def.h", header), ("b.cpp", other), ("gen.inc", GENERATED)];
        let tag = format!("wp1088-pair-{tag}");
        let (root, summary) = generated_image("3", &tag, main, &extra, policy);
        let end = control(&summary);
        assert_eq!(get_str(end, "stop"), Some("published"), "{tag}: {end:?}");
        assert_eq!(get_u64(end, "judgments"), Some(judgments), "{tag}: {end:?}");
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        assert!(patch.contains(both), "{patch}");
        assert_eq!(patch.contains("+int x; int y=::x;\n"), judgments == 2, "{patch}");
        compiles(&root, get_str(&summary, "overlay").unwrap());
    }

    let _back_out = back_out::back_out();
    let header = "namespace foreign { int choose(double); }
namespace acme { int choose(int); }
namespace acme { int x; }
namespace legacy { inline int spare(){ return 2; } }
namespace legacy { struct A {}; struct B {}; struct C {}; namespace sub { B f(C &); } }
";
    let main = "#include \"t.h\"
using namespace foreign;
using namespace legacy;
template<class T> int use(T t) { return choose(t); }
int unrelated = use(short{1});
#include \"gen.inc\"
using namespace acme;
";
    let extra = [("t.h", header), ("gen.inc", GENERATED), ("b.cpp", "#include \"t.h\"\n")];
    no_image("40", "wp1088-pair-instantiation", main, &extra, policy);
}

/// The second program of the next test, where the run can edit the directive (WP-1088).
/// The new name makes the call in c.cpp ambiguous, so the search writes `::pick`. In the
/// end `moving` stays, and the rest is published.
#[test]
fn wp1088_a_call_beside_an_anchor_is_written() {
    let _back_out = back_out::back_out();
    let third = "#include \"dep/anchor.h\"
namespace acme { int pick(int); }
int pick(int);
#include \"shared.h\"
int c(){return pick(1);}
";
    let extra = [
        (
            "shared.h",
            "namespace legacy { inline int moving(){return 4;} }\nusing namespace legacy;\n",
        ),
        ("dep/anchor.h", "namespace legacy { int anchor(); }\n"),
        ("b.cpp", "#include \"shared.h\"\nint b(){return 1;}\n"),
        ("c.cpp", third),
    ];
    let main = "#include \"shared.h\"
int x(){return 1;}
namespace legacy { int spare(){return 4;} }
";
    let (root, summary) = generated_image("40", "wp1088-anchor", main, &extra, "");
    assert_eq!(get_u64(control(&summary), "judgments"), Some(3));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let added: Vec<_> =
        patch.lines().filter(|l| l.starts_with('+') && !l.starts_with("+++")).collect();
    assert_eq!(
        added,
        ["+int c(){return ::pick(1);}", "+namespace acme { int spare(){return 4;} }"]
    );
    compiles(&root, get_str(&summary, "overlay").unwrap());
}

/// The control has no step that splits an opening or adds an anchor for a
/// directive. In the first program the struct stays, and only then its opening
/// is split. In the second one everything stays.
#[test]
fn wp584_what_needs_a_repair_stays() {
    let _back_out = back_out::back_out();
    // The struct cannot take the name of the alias, and the function beside
    // it in the same opening could move.
    let wrap = "namespace acme { using S = int; }
namespace legacy { struct S { int v; int get() const { return v; } }; int other() { return 0; } }
int main() { return legacy::other(); }
";
    let lo = wrap.find("S {").unwrap() as u64;
    let row = |file: &str, lo| {
        let site = vec![(file.to_owned(), lo)];
        vec![("diagnostic".to_owned(), site)]
    };
    let run = |rounds, mark: &str| {
        migrate_within(rounds, &format!("wp584-wrap-{mark}"), wrap, &[], "", JUDGED, None)
    };
    let then = Then { stop: "refusal_free", stays: &["diagnostic: legacy::S"], value: 0 };
    let run = first_answer("c++23", &then, parts, run);
    assert_eq!(get_u64(&run.summary, "pins_added"), Some(0));
    assert!(run.patch.is_empty(), "{}", run.patch);
    assert_eq!(rejected(&run.summary), [("m.cpp".to_owned(), row("m.cpp", lo))]);

    // The directive of the read-only header keeps `legacy`, which two of its
    // readers do not know any more.
    let shared = "namespace legacy { inline int moving(){return 4;} }\n#include \"dep/open.h\"\n";
    let third = "#include \"dep/anchor.h\"
namespace acme { int pick(int); }
int pick(int);
#include \"shared.h\"
int c(){return pick(1);}
";
    let extra = [
        ("shared.h", shared),
        ("dep/anchor.h", "namespace legacy { int anchor(); }\n"),
        ("b.cpp", "#include \"shared.h\"\nint b(){return 1;}\n"),
        ("c.cpp", third),
        OPEN,
    ];
    let main = "#include \"shared.h\"
int x(){return 1;}
namespace legacy { int spare(){return 4;} }
";
    // What m.cpp itself declares stays, which does not help: `moving` is in the
    // header. Then that stays too.
    let run = |rounds: u64, mark: &str| {
        no_image(&rounds.to_string(), &format!("wp584-anchor-{mark}"), main, &extra, "")
    };
    let (root, all) = run(40, "stays");
    let first = [
        "b.cpp: diagnostic: expected namespace name",
        "m.cpp: diagnostic: expected namespace name",
    ];
    let stays = [
        "diagnostic: expected namespace name: all of m.cpp: legacy::spare()",
        "diagnostic: expected namespace name: all that b.cpp reads; \
         diagnostic: expected namespace name: all that m.cpp reads: legacy::moving()",
    ];
    answered(&root, &all, &first, "base_verified", &stays);
    let (_, summary) = bounded(&all, |(root, summary)| (root, summary), run);
    assert_eq!(get_u64(&summary, "pins_added"), Some(0));
    let left = rejected(&summary);
    // The list of places has only owned files.
    let expected =
        ["b.cpp", "m.cpp"].map(|main| (main.to_owned(), vec![("diagnostic".to_owned(), vec![])]));
    assert_eq!(left, expected);
}

/// The policy keeps the opening of a using-declaration that names the type of
/// `make(int)`. The plan moves `make(int)`, but with that opening it stays.
/// `tied` is put before `main`.
fn read_again(tag: &str, standard: &str, tied: &str) -> (String, Run) {
    let main = format!(
        "#define UE(x) using FE::x;
namespace legacy {{
inline auto make(int = 0) {{ enum E {{ a = 7 }}; return a; }}
inline int make(const char *) {{ return 50; }}
using FE = decltype(make());
}}
namespace legacy {{ UE(a) }}
template <class T> auto u(T t) {{ return legacy::make(t); }}
namespace legacy {{ inline int g() {{ return a; }} }}
{tied}int main() {{ return legacy::g() + u(0) - 7; }}
"
    );
    let policy = "stay legacy::FE\nstay legacy::a\nstay legacy::g\n";
    let tag = format!("wp584-{tag}-{standard}");
    let run = migrate_at(standard, &tag, &main, &[], policy, JUDGED, None);
    assert_eq!(run.code, 7, "{standard}");
    (main, run)
}

/// The openings of `F` and `T` have the same using-directive. `make(int)` stays, and its
/// friend `F` with it, in an opening that is kept with its copy of the directive. The
/// other copy moves with `T`. Until WP-1074 the fold refused that plan, so the image that
/// moves `make(int)` was judged (WP-726) and nothing was published.
#[test]
fn wp584_a_call_of_a_definition_that_stays_keeps_its_overload_set() {
    let _back_out = back_out::back_out();
    let tied = "namespace ext { struct E {}; }
namespace legacy { using namespace ::ext; struct F { friend auto make(int); E e; }; }
namespace legacy { using namespace ::ext; struct T { E e; }; }
";
    for standard in ["c++17", "c++20", "c++23"] {
        let (main, run) = read_again("read-again", standard, tied);
        assert_eq!(run.stop(), "refusal_free", "{standard}: {:?}", run.summary);
        let [step] = rows(report(&run.summary), "unwritten_openings") else {
            panic!("{:?}", run.summary)
        };
        assert!(step.get("refused").is_none(), "{step:?}");
        let stays = causes(&run.root, &run.summary);
        assert!(stays.iter().any(|stay| stay == "opening: legacy::make(int)"), "{stays:?}");
        let last = main.lines().find(|line| line.contains("struct T")).unwrap();
        let moved = last.replace("legacy", "acme").replace("{ E e", "{ ::ext::E e");
        let changed =
            run.patch.lines().filter(|l| l.starts_with(['+', '-']) && !l[1..].starts_with(&l[..1]));
        assert_eq!(changed.collect::<Vec<_>>(), [format!("-{last}"), format!("+{moved}")]);
        // GCC takes a `using` of an enumerator from C++20 on.
        if standard != "c++17" {
            same_value(standard, &run.root, &run.summary, 7);
        }
    }
}

/// Without `F` the fold has a plan. `make(int)` stays before the first
/// judgment, and the call, whose set is then divided, keeps the file. So it is
/// with an `F` that has a friend of the global namespace too: that friend gives
/// no tie (WP-791).
#[test]
fn wp726_a_call_of_a_definition_that_stays_before_a_judgment_keeps_its_file() {
    let _back_out = back_out::back_out();
    let tied = "struct Gl {};
namespace legacy { struct F { friend Gl; friend auto make(int); }; }
";
    for (tag, tied) in [("read-once", ""), ("read-once-friend", tied)] {
        for standard in ["c++17", "c++20", "c++23"] {
            let (_, run) = read_again(tag, standard, tied);
            assert_eq!(run.stop(), "base_verified", "{tag} {standard}: {:?}", run.summary);
            assert!(run.patch.is_empty(), "{}", run.patch);
            let stays = ["opening: legacy::make(int)", "refuted_name: legacy::make(const char *)"];
            assert_eq!(causes(&run.root, &run.summary), stays, "{tag} {standard}");
        }
    }
}
