//! WP-584. Where a run of the judged control ends: at the gate that it shares
//! with the ladder loop, at a rejected reader, or with the image that the
//! ladder loop publishes too. Every program runs as C++23.
use super::wp438_judge::{run_configured, run_with_standard};
use super::wp463_ladders::{report, rows};
use super::wp571_split::{LADDERS, Run, migrate_at};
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
    let why = control(summary).get("unpublished").unwrap();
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

/// Two readers select different overloads at one macro site. The new spelling
/// is right for each of them, but one spelling of the site has two meanings.
/// Neither reader is rejected and only the gate holds the image back. The
/// ladder loop asks the same gate, and publishes nothing.
#[test]
fn wp584_limit_one_macro_site_that_selects_two_overloads_is_not_published() {
    let header = "#pragma once
namespace legacy { inline int pick(int) { return 1; } inline int pick(double) { return 2; } }
#define CALL(x) legacy::pick(x)
";
    let main = "#include \"h.h\"\nint g();\nint main() { return CALL(1) * 10 + g(); }\n";
    let extra = [("h.h", header), ("b.cpp", "#include \"h.h\"\nint g() { return CALL(1.0); }\n")];
    let run = |tag, mode| migrate(tag, main, &extra, "", mode);
    let judged = run("wp584-overloads", JUDGED);
    let c = control(&judged.summary);
    assert_eq!((judged.stop(), get_str(c, "stop")), ("gate_rejected", Some("gate_rejected")));
    assert_eq!(get_u64(c, "judgments"), Some(2));
    assert!(judged.patch.is_empty(), "{}", judged.patch);
    assert!(rejected(&judged.summary).is_empty() && rows(c, "failure_readers").is_empty());
    let why = c.get("unpublished").unwrap();
    assert_eq!(why.get("publishable"), Some(&Value::Bool(false)));
    let [issue] = rows(why, "issues") else { panic!("{why:?}") };
    let cause = (get_str(issue, "cause"), get_str(issue, "why"));
    assert_eq!(cause, (Some("spelling"), Some("denotes_other")));
    let text = text(&judged);
    assert!(text.contains("judged control: gate_rejected, 2 judgment(s)\n"), "{text}");
    assert!(text.contains("blocked by spelling denotes_other\n"), "{text}");

    let ladder = run("wp584-overloads-ladders", LADDERS);
    assert!(ladder.patch.is_empty(), "{}", ladder.patch);
}

/// The moved function would become the one that a read-only header declares
/// in the new namespace. Every reader accepts the image.
#[test]
fn wp584_a_merge_with_a_function_that_stays_is_held_back_by_the_gate() {
    let main = "namespace legacy { int hook(int x) { return x; } }\n";
    let other = "#include \"dep/d.h\"\nint main() { return 0; }\n";
    let extra = [("dep/d.h", "namespace acme { int hook(int); }\n"), ("b.cpp", other)];
    for (tag, mode) in [("wp584-merge", JUDGED), ("wp584-merge-ladders", LADDERS)] {
        let run = migrate(tag, main, &extra, "", mode);
        assert!(run.patch.is_empty(), "{tag}: {}", run.patch);
        if mode == JUDGED {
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
    let main = "namespace legacy { inline int a() { return 1; } }
namespace acme { inline int z() { return 2; } }
using namespace legacy;
using namespace acme;
int main() { return a() * 10 + z(); }
";
    let run = migrate("wp584-doubled-directive", main, &[], "", JUDGED);
    assert_eq!(get_str(control(&run.summary), "stop"), Some("published"));
    let doubled = "+using namespace ::acme;\n using namespace acme;";
    assert!(run.patch.contains(doubled), "{}", run.patch);
}

/// Two readers want the next spelling of the name in the shared header and a
/// third one cannot read it: after its `C`, `::acme::S` is one name. The
/// trial is refused and leaves nothing behind. The header keeps the control's
/// spelling, the third reader stays accepted, and the step of the other site
/// is still found alone.
#[test]
fn wp584_a_step_that_cures_two_readers_and_harms_a_third_is_undone() {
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
    let run = migrate("wp584-cures-two", &main, &extra, "", JUDGED);
    let c = control(&run.summary);
    assert_eq!(get_str(c, "stop"), Some("rejected"), "{c:?}");
    assert!(run.patch.is_empty(), "{}", run.patch);
    let mut states: Vec<_> =
        rows(c, "units").iter().map(|u| get_str(u, "state").unwrap()).collect();
    states.sort_unstable();
    assert_eq!(states, ["accepted", "accepted", "refuted", "withdrawn"], "{c:?}");
    assert_eq!(main_files(&rejected(&run.summary)), ["a.cpp", "b.cpp"], "{c:?}");
}

/// No image is published, and the control has no step left. The rejected
/// readers are returned.
fn ends_rejected(tag: &str, main: &str, extra: &[(&str, &str)], policy: &str) -> Rejected {
    let root = test_root(tag);
    let generated = root.join("src/gen.inc");
    let rebuilt = ["--judged-control", "--rebuilt", generated.to_str().unwrap()];
    let has = extra.iter().any(|(path, _)| *path == "gen.inc");
    let options = if has { &rebuilt[..] } else { JUDGED };
    let summary = run_with_standard(&root, "", main, policy, extra, options, "c++23");
    let c = control(&summary);
    assert_eq!(get_str(c, "stop"), Some("rejected"), "{tag}: {c:?}");
    assert_eq!(get_str(c, "forward_stop"), Some("nothing_to_propose"), "{tag}");
    assert_eq!(get_u64(&summary, "pins_added"), Some(0), "{tag}");
    assert_eq!(summary.get("overlay"), Some(&Value::Null), "{tag}");
    assert_eq!(fs::read_to_string(root.join("final.patch")).unwrap(), "", "{tag}");
    rejected(&summary)
}

/// The macro's parameter is the new namespace's name, so its body cannot
/// name it. Only an import of the old spelling helps, which the control
/// does not have. With 26 such headers one reader has a row for each.
#[test]
fn wp584_a_name_that_needs_an_import_ends_rejected() {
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
            if n > 1 {
                files.push(("others.cpp".into(), (1..n).map(user).collect()));
                let mut every: Vec<_> = (1..n).map(at).collect();
                every.sort_unstable();
                expected.push(("others.cpp".into(), every));
            }
            let files: Vec<_> = files.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
            let tag = format!("wp584-imports-{n}-{name}");
            let left = ends_rejected(&tag, &user(0), &files, "stay legacy::other0\n");
            assert_eq!(left, expected, "{tag}");
        }
    }
}

const GENERATED: &str = "static A g(C &c) { return A(); }
B sub::f(C &c) { A a; return B(); }
";

/// A generated file finds its names through a directive that moves. It cannot
/// be edited, and only a second directive would let it parse.
#[test]
fn wp584_a_generated_file_that_needs_two_directives_ends_rejected() {
    let header = "namespace acme { int x; }
namespace legacy { int spare(){return 2;} }
namespace legacy { struct A {}; struct B {}; struct C {}; namespace sub { B f(C &); } }
using namespace legacy;
";
    let main = "#include \"def.h\"\n#include \"gen.inc\"\nusing namespace acme;\n";
    let harm = "#include \"def.h\"\nint x; int y=x;\n";
    for (tag, other) in [("safe", "#include \"def.h\"\n"), ("harm", harm)] {
        let extra = [("def.h", header), ("b.cpp", other), ("gen.inc", GENERATED)];
        let tag = format!("wp584-pair-{tag}");
        let left = ends_rejected(&tag, main, &extra, "stay legacy::spare\n");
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
using namespace legacy;
template<class T> int use(T t) { return choose(t); }
int unrelated = use(short{1});
#include \"gen.inc\"
using namespace acme;
";
    let extra = [("t.h", header), ("gen.inc", GENERATED), ("b.cpp", "#include \"t.h\"\n")];
    let left = ends_rejected("wp584-instantiation", main, &extra, "stay legacy::spare\n");
    assert_eq!(main_files(&left), ["m.cpp"], "{left:?}");
}

/// The control neither splits an opening nor adds an anchor for a directive.
#[test]
fn wp584_a_program_that_needs_a_repair_ends_rejected() {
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
    let left = ends_rejected("wp584-wrap", wrap, &[], "");
    assert_eq!(left, [("m.cpp".to_owned(), row("m.cpp", lo))]);

    // The directive of the shared header may keep `legacy`, which two of its
    // readers do not know any more, or name `acme`, which makes the call in
    // c.cpp ambiguous.
    let shared = "namespace legacy { inline int moving(){return 4;} }\nusing namespace legacy;\n";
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
    ];
    let main = "#include \"shared.h\"
int x(){return 1;}
namespace legacy { int spare(){return 4;} }
";
    let lo = shared.rfind("legacy").unwrap() as u64;
    let left = ends_rejected("wp584-anchor", main, &extra, "");
    let expected = ["b.cpp", "m.cpp"].map(|main| (main.to_owned(), row("shared.h", lo)));
    assert_eq!(left, expected);
}

/// The plan moves `make(int)`, and the image keeps it, because a macro writes
/// a using-declaration that names its type. The set that `legacy::make(t)`
/// may name is read again for that image, so the call is refuted too. No pin
/// and no withdrawal takes part.
#[test]
fn wp584_a_call_of_a_definition_that_stays_is_read_again() {
    let main = "#define UE(x) using FE::x;
namespace legacy {
inline auto make(int = 0) { enum E { a = 7 }; return a; }
inline int make(const char *) { return 50; }
using FE = decltype(make());
}
namespace legacy { UE(a) }
template <class T> auto u(T t) { return legacy::make(t); }
namespace legacy { inline int g() { return a; } }
int main() { return legacy::g() + u(0) - 7; }
";
    let policy = "stay legacy::FE\nstay legacy::a\nstay legacy::g\n";
    let run = migrate("wp584-read-again", main, &[], policy, JUDGED);
    assert!(run.patch.is_empty(), "{}", run.patch);
    assert_eq!(run.stop(), "rejected");
    let [(_, rows)] = &rejected(&run.summary)[..] else { panic!("{:?}", run.summary) };
    let call = main.find("legacy::make(t)").unwrap() as u64;
    let binding: Vec<_> = rows.iter().filter(|(reason, _)| reason == "binding").collect();
    assert_eq!(binding, [&("binding".to_owned(), vec![("m.cpp".to_owned(), call)])], "{rows:?}");
}
