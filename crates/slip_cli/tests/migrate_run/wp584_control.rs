//! WP-584. The judged control publishes an image that one comparison
//! accepted whole, or none. It never pins.
use super::built::{gcc, with_linker};
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::{report, rows};
use super::wp571_split::{LADDERS, OPEN, Run, USER, migrate_at, migrate_values, programs};
use super::wp584_compilers::code_at;
use super::wp584_operators::judged_image;
use super::*;

const JUDGED: &[&str] = &["--judged-control"];

/// Each program gives the same result as C++20 and C++23, and runs as C++23.
pub(super) fn migrate(
    tag: &str,
    main: &str,
    extra: &[(&str, &str)],
    policy: &str,
    options: &[&str],
    define: Option<&str>,
) -> Run {
    migrate_at("c++23", tag, main, extra, policy, options, define)
}

fn control(summary: &Value) -> &Value {
    assert_eq!(get_u64(summary, "pins_added"), Some(0));
    // The control plans once, whatever it finds.
    assert_eq!(rows(summary, "rounds").len(), 1);
    let c = report(summary).get("judged_control").unwrap();
    assert_eq!(get_str(c, "forward_stop"), Some("nothing_to_propose"), "{c:?}");
    assert_eq!(get_u64(c, "reader_retries"), Some(0));
    assert!(rows(c, "outside_readers").is_empty());
    c
}

/// The state of each unit. All units of this engine are single steps.
fn steps(control: &Value) -> Vec<&str> {
    let mut states: Vec<_> = rows(control, "units")
        .iter()
        .map(|unit| {
            let [delta] = rows(unit, "deltas") else { panic!("{unit:?}") };
            assert_eq!(get_str(delta, "kind"), Some("step"));
            get_str(unit, "state").unwrap()
        })
        .collect();
    states.sort_unstable();
    states
}

/// Nothing is published. Returns the rows of the one rejected reader, by
/// its reason and whether a site is named.
fn unpublished<'a>(summary: &'a Value, patch: &str, main: &str) -> Vec<(&'a str, bool)> {
    let c = control(summary);
    assert_eq!(get_str(c, "stop"), Some("rejected"), "{c:?}");
    assert_eq!(get_str(summary, "stop_reason"), Some("rejected"));
    assert_eq!(summary.get("overlay"), Some(&Value::Null));
    assert!(patch.is_empty(), "{patch}");
    assert!(rows(summary.get("sides").unwrap(), "movers").is_empty());
    let [reader] = rows(c.get("unpublished").unwrap(), "readers") else { panic!("{c:?}") };
    assert!(get_str(reader, "main").unwrap().ends_with(main), "{reader:?}");
    assert_eq!(rows(c, "failure_readers"), std::slice::from_ref(reader.get("observer").unwrap()));
    let row = |r: &'a Value| (get_str(r, "reason").unwrap(), !rows(r, "sites").is_empty());
    rows(reader, "rows").iter().map(row).collect()
}

fn run(tag: &str, source: &str, extra: &[(&str, &str)]) -> (Value, String) {
    let root = test_root(tag);
    let summary = run_with_standard(&root, "40", source, "", extra, JUDGED, "c++23");
    (summary, fs::read_to_string(root.join("final.patch")).unwrap_or_default())
}

const USE: &str = "namespace legacy { int k(){return 7;} }
namespace other { namespace acme { int k(); } }
using namespace other;
int g(){return legacy::k();}
";

/// `acme::` is ambiguous at the call, so its reader rejects one spelling
/// before the second. Two entities offer the first, which is one step
/// (WP-610).
#[test]
fn wp584_steps_reach_the_spelling_every_reader_accepts() {
    let run = migrate("wp584-steps", USE, &[("b.cpp", "int main() {}\n")], "", JUDGED, None);
    let c = control(&run.summary);
    assert_eq!(get_str(c, "stop"), Some("published"), "{c:?}");
    assert_eq!(run.stop(), "refusal_free");
    assert_eq!(get_u64(c, "judgments"), Some(2));
    assert_eq!(steps(c), ["accepted"]);
    assert!(c.get("unpublished").is_none());
    assert!(run.patch.contains("+int g(){return ::acme::k();}"), "{}", run.patch);
    run.sides_agree();
}

/// Here the call has three spellings, and only the last names `f`.
#[test]
fn wp584_a_step_that_did_not_help_is_withdrawn() {
    let source = "namespace legacy { namespace sys { int f() { return 7; } } }
namespace other { namespace msys { int f(); } namespace legacy { namespace msys { int f(); } } }
using namespace legacy;
using namespace other;
int q() { return sys::f(); }
int main() { return q(); }
";
    let options = ["--judged-control", "--from", "legacy::sys", "--to", "legacy::msys"];
    for standard in ["c++17", "c++20", "c++23"] {
        let tag = format!("wp584-three-{standard}");
        let run = migrate_at(standard, &tag, source, &[], "", &options, None);
        let c = control(&run.summary);
        assert_eq!(get_str(c, "stop"), Some("published"), "{standard}: {c:?}");
        assert_eq!(get_u64(c, "judgments"), Some(3), "{standard}");
        assert_eq!(steps(c), ["accepted", "withdrawn"], "{standard}");
        let call = "+int q() { return ::legacy::msys::f(); }";
        assert!(run.patch.contains(call), "{standard}: {}", run.patch);
        assert_eq!(run.code, 7, "{standard}");
        run.sides_agree();
    }
}

/// One reader that no step can help holds back the image of all.
#[test]
fn wp584_a_rejected_reader_stops_the_run_without_an_image() {
    let source = "namespace acme { int f(int x){return x;} }
namespace legacy { int f(long x){return x;} }
#define FUN ::legacy::f
int main(){return FUN(0);}
namespace legacy { struct S {}; int other(S) { return 1; } }
";
    let (summary, patch) = run("wp584-conversion", source, &[("c.cpp", USE)]);
    assert_eq!(unpublished(&summary, &patch, "/m.cpp"), [("finding", true)]);
    assert_eq!(steps(control(&summary)), ["accepted"]);
}

/// The only candidate is the original spelling, and the reader rejects it.
/// The ladder loop pins here. The control has no step left and stops.
#[test]
fn wp584_no_rung_left_is_a_stop_and_not_a_pin() {
    let source = "namespace legacy { int f() { return 0; } }
#define DISCARD_PASTE(...)
#define XX(x) (#x, DISCARD_PASTE(prefix_ ## x) x)
int main() { return XX(legacy::f()); }
namespace legacy { struct S {}; int other(S) { return 1; } }
";
    let (summary, patch) = run("wp584-pin", source, &[]);
    assert_eq!(unpublished(&summary, &patch, "/m.cpp"), [("diagnostic", true)]);
    assert_eq!(get_u64(control(&summary), "judgments"), Some(1));
    assert!(steps(control(&summary)).is_empty());
}

/// A directive without a moving subject may go back to its own spelling.
/// That parses, and the reader's next rejection is another one.
#[test]
fn wp584_the_original_spelling_is_a_step_without_a_moving_subject() {
    let source = "#include \"x.h\"
using namespace legacy;
using namespace sub;
#include \"dep/other.h\"
";
    let x = "#include \"dep/d.h\"
namespace legacy { namespace sub { int f(){return 4;} } int g(){return 1;} }
";
    let extra = [
        ("x.h", x),
        ("dep/d.h", "namespace legacy { int dep(); }\n"),
        ("dep/other.h", "namespace legacy { namespace sub { int keep(); } }\n"),
    ];
    let (summary, patch) = run("wp584-follower", source, &extra);
    let left = unpublished(&summary, &patch, "/m.cpp");
    assert!(!left.is_empty() && left.iter().all(|(why, _)| *why == "finding"), "{left:?}");
    let c = control(&summary);
    assert_eq!(get_u64(c, "judgments"), Some(2));
    let last = rows(c, "generations").last().unwrap();
    assert_eq!(rows(&rows(last, "trials")[0], "changed").len(), 1);
}

/// One reader has both halves of the entity. Verify does not accept it, but
/// only the stale row names what is split. The reader is charged, the
/// search goes on, and `migrate` links whatever is published.
#[test]
fn wp584_a_split_entity_rejects_its_reader() {
    programs(|name, main, extra, define, planned| {
        let run: Run = migrate(&format!("wp584-{name}"), main, extra, "", JUDGED, define);
        run.sides_agree();
        if planned {
            assert_eq!(run.stop(), "base_verified", "{name}");
            assert_eq!(get_str(control(&run.summary), "stop"), Some("published"));
            assert!(run.patch.is_empty(), "{name}: {}", run.patch);
            return;
        }
        let reader = unpublished(&run.summary, &run.patch, "/m.cpp");
        assert_eq!(reader, [("split", true)], "{name}");
        let c = control(&run.summary);
        assert_eq!(steps(c), ["accepted"], "{name}");
        let [issue] = rows(c.get("unpublished").unwrap(), "issues") else { panic!("{c:?}") };
        assert_eq!(get_str(issue, "cause"), Some("split"));
        assert_eq!(get_str(issue, "name"), Some("legacy::f()"));
        assert_eq!(issue.get("pin"), Some(&Value::Null));
    });
}

/// The halves of `f` are in two files. Each reader agrees with its own
/// pre-image, so verify accepts both, but the program does not link. Only
/// the split verdict holds this image back.
#[test]
fn wp584_a_split_between_two_readers_is_not_published() {
    let both = "#define BOTH(N) OPEN { } namespace N { void f() {} }\nBOTH(legacy)\n";
    let run = migrate(
        "wp584-two-readers",
        &format!("{OPEN}{both}"),
        &[("b.cpp", USER)],
        "",
        JUDGED,
        None,
    );
    assert_eq!(unpublished(&run.summary, &run.patch, "/b.cpp"), [("split", true)]);
    let c = control(&run.summary);
    // Verify accepts the reader with the stale row, and has nothing against
    // the other one.
    let [reader] = rows(c, "unverified") else { panic!("{c:?}") };
    assert!(get_str(reader, "main").unwrap().ends_with("/b.cpp"), "{reader:?}");
    assert_eq!(get_str(reader, "reasons"), Some("stale"));
    assert_eq!(reader.get("accepted"), Some(&Value::Bool(true)));
    assert!(rows(c, "stopped_by_verify_alone").is_empty(), "{c:?}");
    let [issue] = rows(c.get("unpublished").unwrap(), "issues") else { panic!("{c:?}") };
    assert_eq!(get_str(issue, "cause"), Some("split"));

    // The first image the run judged, written out.
    let image = rows(report(&run.summary), "blame")[0].get("overlay").unwrap().as_str().unwrap();
    let store = Store::open(&run.root.join("store"), Access::Shared).unwrap();
    let id = Digest::from_hex(image).unwrap();
    let overlay = store.read_object(Object::Overlay, &id).unwrap().unwrap();
    let overlay = Overlay::from_bytes(&overlay).unwrap();
    let moved = run.root.join("image");
    fs::create_dir(&moved).unwrap();
    for (file, text) in [
        ("b.cpp", USER.replace("legacy", "acme")),
        ("m.cpp", format!("{}{both}", OPEN.replace("legacy", "acme"))),
    ] {
        let at = overlay.find(run.root.join("src").join(file).as_os_str().as_bytes()).unwrap();
        let post = store.read_blob(&overlay.files[at].post.content).unwrap().unwrap();
        assert_eq!(String::from_utf8(post).unwrap(), text);
        fs::write(moved.join(file), text).unwrap();
    }
    let mut clang = oracle::oracle().link();
    clang.arg("-std=c++23").args(["m.cpp", "b.cpp"].map(|f| moved.join(f)));
    let out = clang.arg("-o").arg(moved.join("prog")).output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && err.contains("acme::f()"), "{err}");
}

/// Two directives claim one name under this rule, so one reader has no plan
/// at all. It is judged and rejected. The other readers go on to their own
/// answers, and only the missing plan holds back the image.
#[test]
fn wp584_a_reader_without_a_plan_is_rejected_and_the_others_go_on() {
    let directives = "using namespace legacy;\nusing namespace sys;\n";
    let header = "namespace legacy { namespace sys { int f(); } }\n";
    let definition = "#include \"a.h\"
namespace legacy { namespace sys { int f() { return 7; } } }
";
    let user = "#include \"a.h\"
namespace other { namespace msys { int f(); } }
using namespace legacy;
using namespace other;
int q() { return sys::f(); }
namespace legacy { namespace sys { int moved() { return 2; } } }
";
    let extra = [("a.h", header), ("d.cpp", definition), ("n.cpp", user)];
    let options = ["--judged-control", "--from", "legacy::sys", "--to", "legacy::msys"];
    let run = |tag: &str, main: &str| {
        let root = test_root(tag);
        let main = format!("#include \"a.h\"\n{main}int main() {{ return g(); }}\n");
        let summary = run_with_standard(&root, "20", &main, "", &extra, &options, "c++23");
        (summary, fs::read_to_string(root.join("final.patch")).unwrap_or_default())
    };
    let programs = [
        ("global", format!("{directives}int g() {{ return f(); }}\n")),
        ("qualuse", format!("{directives}int g() {{ return sys::f(); }}\n")),
        (
            "withext",
            format!(
                "namespace legacy {{ int h() {{ return 0; }} }}\n{directives}\
                 int g() {{ return f() + h(); }}\n"
            ),
        ),
    ];
    for (name, main) in programs {
        let (summary, patch) = run(&format!("wp584-unplanned-{name}"), &main);
        let left = unpublished(&summary, &patch, "/m.cpp");
        assert_eq!(left.iter().filter(|row| **row == ("map_failed", false)).count(), 1, "{left:?}");
        assert!(left.contains(&("diagnostic", false)), "{name}: {left:?}");
        assert_eq!(steps(control(&summary)), ["accepted"], "{name}");
    }
    let (summary, patch) = run("wp584-unplanned-twin", "int g() { return legacy::sys::f(); }\n");
    assert_eq!(get_str(control(&summary), "stop"), Some("published"));
    assert_eq!(steps(control(&summary)), ["accepted"]);
    for line in ["int q() { return legacy::msys::f(); }", "msys { int moved() { return 2; } } }"] {
        assert!(patch.lines().any(|l| l.starts_with('+') && l.ends_with(line)), "{patch}");
    }
}

/// `g` calls an operator through a directive, in the bound of a
/// variable-length array. The digest does not support that type, so verify
/// cannot decide `g`.
fn bound(name: &str, hidden: &str, mode: &str) -> Run {
    let header = "enum U { u0, u1 };
namespace legacy { namespace sys {
inline int operator+(U, U) { return 7; }
inline int f() { return 1; }
} }
";
    let main = format!(
        "#include \"a.h\"
namespace legacy {{ namespace w {{ {hidden}
int g() {{ using namespace sys; return sizeof(char[u0 + u0 + 1]) == 8 ? 7 : 50; }}
}} }}
int main() {{ return legacy::w::g(); }}
"
    );
    let options = [mode, "--from", "legacy::sys", "--to", "legacy::msys"];
    migrate(&format!("wp584-bound-{name}"), &main, &[("a.h", header)], "", &options, None)
}

/// Verify's only answer is that it cannot decide. That is all it refuses alone
/// since WP-609: a row that says that something changed is the judge's finding.
fn undecided(run: &Run, name: &str) {
    let left = unpublished(&run.summary, &run.patch, "/m.cpp");
    assert!(left.iter().all(|row| *row == ("unverified", false)), "{name}: {left:?}");
    let c = control(&run.summary);
    let [reader] = rows(c, "stopped_by_verify_alone") else { panic!("{name}: {c:?}") };
    assert_eq!(reader.get("final"), Some(&Value::Bool(true)), "{name}");
    let why = c.get("unpublished").unwrap();
    assert_eq!(why.get("publishable"), Some(&Value::Bool(false)), "{name}");
    let [unverified] = rows(c, "unverified") else { panic!("{name}: {c:?}") };
    assert_eq!(unverified.get("accepted"), Some(&Value::Bool(false)), "{name}");
    assert_eq!(unverified.get("observer"), reader.get("observer"), "{name}");
    let kinds: Vec<_> = rows(reader, "rows").iter().map(|r| get_str(r, "kind")).collect();
    assert!(kinds.contains(&Some("Indeterminate")), "{name}: {kinds:?}");
}

/// Why an undecided reader is rejected. The directive's new spelling finds
/// `w::msys`, so the operator is lost: 7 before the move and 50 after it.
#[test]
fn wp584_a_changed_answer_that_verify_cannot_decide_is_not_published() {
    undecided(&bound("wrong", "namespace msys { }", JUDGED[0]), "wrong");
}

/// A STATED LIMIT, not wanted behaviour, and the price of the rule above.
/// Without `w::msys` the image is right, and the reader is undecided too.
/// The ladder loop has the same gate, and finds nothing else to repair.
#[test]
fn wp584_limit_a_right_image_that_verify_cannot_decide_is_not_published() {
    undecided(&bound("right", "", JUDGED[0]), "right");
    bound("right-ladders", "", LADDERS[0]).withheld("right-ladders");
}

const UNRELATED: &str = "namespace legacy { int unrelated() { return 0; } }\n";

/// The values of the program and of the first image the run judged, with Clang and, if
/// it is there, GCC.
fn judged_values(run: &Run, standard: &str) -> [Option<i32>; 2] {
    let image = judged_image(&run.root, &run.summary);
    let programs = [run.root.join("src/m.cpp"), image.join("m.cpp")];
    let clang =
        programs.each_ref().map(|main| code_at(standard, &run.root, oracle::oracle().link(), main));
    if let Some(gcc) = gcc("the judged image") {
        let with_gcc =
            programs.each_ref().map(|main| code_at(standard, &run.root, with_linker(&gcc), main));
        assert_eq!(with_gcc, clang, "{standard}");
    }
    clang
}

/// `call` stays, and so does the class of its argument. The overload `f` moves, so the
/// `requires` no longer finds it.
fn requires(name: &str, standard: &str, otherwise: u8) -> Run {
    let main = format!(
        "{TYPE}namespace legacy {{ template <class T> int call(T x) {{
  if constexpr (requires {{ f(x); }}) return 9; else return {otherwise}; }} }}
{LATER}int main() {{ return legacy::call(legacy::A{{}}); }}
{UNRELATED}"
    );
    let tag = format!("wp584-requires-{name}-{standard}");
    migrate_at(standard, &tag, &main, &[], STAY, JUDGED, None)
}

fn c_linkage(name: &str, standard: &str, otherwise: u8) -> Run {
    let dep = "namespace acme { extern \"C\" int cf(int, int = 3); }\n";
    let main = format!(
        "#include \"dep/dep.h\"
namespace legacy {{ extern \"C\" int cf(int x, int y) {{ return x + y; }} }}
namespace app {{ template <class T> int f(T t) {{
  if constexpr (requires {{ legacy::cf(t); }}) return {otherwise}; else return 4; }} }}
int main() {{ return app::f(1); }}
{UNRELATED}"
    );
    let tag = format!("wp584-c-linkage-{name}-{standard}");
    migrate_at(standard, &tag, &main, &[("dep/dep.h", dep)], "", JUDGED, None)
}

/// The judge itself rejects the reader, by what changed.
fn stopped_by_the_judge(run: &Run, name: &str) {
    let left = unpublished(&run.summary, &run.patch, "/m.cpp");
    assert!(!left.is_empty(), "{name}");
    assert!(left.iter().all(|(why, _)| *why == "finding"), "{name}: {left:?}");
    let c = control(&run.summary);
    assert!(rows(c, "stopped_by_verify_alone").is_empty(), "{name}: {c:?}");
}

/// The default argument of the C function's other declaration comes into
/// view with the move, so a `requires` in a template changes its answer.
/// The program returned 4, and the image 3. The changed answer is a row of
/// the template, and the judge refuses it (WP-609).
#[test]
fn wp584_a_changed_requires_answer_of_a_c_function_is_not_published() {
    for standard in ["c++20", "c++23"] {
        let run = c_linkage("wrong", standard, 3);
        stopped_by_the_judge(&run, "c linkage");
        assert_eq!(judged_values(&run, standard), [Some(4), Some(3)], "{standard}");
    }
}

/// The same without C linkage: 4 for 9.
#[test]
fn wp584_a_changed_requires_answer_is_not_published() {
    for standard in ["c++20", "c++23"] {
        let run = requires("wrong", standard, 4);
        stopped_by_the_judge(&run, "requires");
        assert_eq!(judged_values(&run, standard), [Some(9), Some(4)], "{standard}");
    }
}

/// A STATED LIMIT, not wanted behaviour. This image is right, since both
/// answers of the `requires` return 4. The judge refuses the changed answer
/// and does not see that nothing depends on it.
#[test]
fn wp584_limit_a_right_image_that_joins_a_c_function_is_not_published() {
    for standard in ["c++20", "c++23"] {
        let run = c_linkage("right", standard, 4);
        stopped_by_the_judge(&run, "equal answers");
        assert_eq!(judged_values(&run, standard), [Some(4), Some(4)], "{standard}");
    }
}

/// A STATED LIMIT, not wanted behaviour. This image is right, since both
/// answers of the `requires` return 9. The judge refuses the changed answer
/// and does not see that nothing depends on it.
#[test]
fn wp584_limit_a_right_image_that_verify_does_not_accept_is_not_published() {
    for standard in ["c++20", "c++23"] {
        let run = requires("right", standard, 9);
        stopped_by_the_judge(&run, "equal answers");
        assert_eq!(judged_values(&run, standard), [Some(9), Some(9)], "{standard}");
    }
}

/// One overload is read-only and stays, so the set's other members cannot
/// move away from it. The gate that all modes share refuses this one.
#[test]
fn wp584_a_set_of_which_a_part_stays_is_not_published() {
    let dep = "namespace legacy { inline long h(long) { return 7; } }\n";
    let main = format!(
        "#include \"dep/dep.h\"
namespace other {{ inline int h(double) {{ return 2; }} }}
namespace legacy {{ inline int h(int) {{ return 1; }} using other::h; }}
template <class T> int call(T (*)(T), long) {{ return 7; }}
int call(int (*)(int), int) {{ return 8; }}
int main() {{ return call(legacy::h, 1L); }}
{UNRELATED}"
    );
    let run = migrate("wp584-part-stays", &main, &[("dep/dep.h", dep)], "", JUDGED, None);
    // The reader itself found another function at the call.
    let mut left = unpublished(&run.summary, &run.patch, "/m.cpp");
    left.sort_unstable();
    assert_eq!(left, [("binding", true), ("finding", true)]);
    assert!(rows(control(&run.summary), "stopped_by_verify_alone").is_empty());
    let text = fs::read_to_string(run.root.join("stdout")).unwrap();
    let (file, lo) = (run.root.join("src/m.cpp"), main.find("call(legacy::h").unwrap());
    let file = file.display();
    let first = format!("judged control: rejected, 1 judgment(s)\nrejected {file} rows=2\n");
    assert!(text.contains(&first), "{text}");
    for why in ["binding", "finding"] {
        assert!(text.contains(&format!("\n  {why} at {file}:{lo}\n")), "{text}");
    }
}

const TYPE: &str = "namespace legacy { struct A {}; }\n";
const GENERIC: &str = "namespace legacy { template <class T> int f(T) { return 4; } }\n";
const CALL: &str = "namespace legacy { template <class T> int call(T x) { return f(x); } }\n";
const LATER: &str = "namespace legacy { inline int f(A) { return 9; } }\n";
const STAY: &str = "stay legacy::call\nstay legacy::A\n";

fn lookup(name: &str, parts: &[&str], dep: &str, policy: &str) -> Run {
    let main = format!(
        "#include \"dep/dep.h\"\n{TYPE}{}int main() {{ return legacy::call(legacy::A{{}}); }}\n",
        parts.concat()
    );
    let tag = format!("wp584-lookup-{name}");
    migrate(&tag, &main, &[("dep/dep.h", dep)], policy, JUDGED, None)
}

/// Only the argument's namespace leads the kept call to the later overload.
/// With the overload moved it calls the generic one: 9 before, 4 after.
#[test]
fn wp584_a_kept_call_that_loses_its_overload_is_not_published() {
    // The generic one is read-only, so the first image parses.
    let run = lookup("read-only", &[CALL, LATER], GENERIC, STAY);
    stopped_by_the_judge(&run, "later overload");

    // With the generic one moved as well, the kept call names nothing.
    let run = lookup("later", &[GENERIC, CALL, LATER], "", STAY);
    let left = unpublished(&run.summary, &run.patch, "/m.cpp");
    assert!(left.iter().any(|(why, _)| *why == "diagnostic"), "{left:?}");
}

/// A STATED LIMIT, not wanted behaviour. Both programs have a right image,
/// which returns 9 as they do. It needs a `using` declaration that lets the
/// kept call find the moved template. The ladder loop adds one as a repair.
/// The control only chooses among the steps of the sites, and has none here.
#[test]
fn wp584_limit_an_image_that_needs_a_new_declaration_is_not_published() {
    let run = lookup("type-moves", &[GENERIC, CALL, LATER], "", "stay legacy::call\n");
    let left = unpublished(&run.summary, &run.patch, "/m.cpp");
    assert!(left.iter().any(|(why, _)| *why == "finding"), "{left:?}");

    let run = lookup("earlier", &[GENERIC, LATER, CALL], "", STAY);
    let left = unpublished(&run.summary, &run.patch, "/m.cpp");
    assert!(left.iter().any(|(why, _)| *why == "diagnostic"), "{left:?}");
}

/// The type moves together with its overload, and the kept call still
/// finds it. No reader is unverified, and the image is published.
#[test]
fn wp584_a_kept_call_that_keeps_its_overload_is_published() {
    let run = lookup("both", &[CALL, LATER], GENERIC, "stay legacy::call\n");
    let c = control(&run.summary);
    assert_eq!(get_str(c, "stop"), Some("published"), "{c:?}");
    assert!(run.patch.contains("+namespace acme { inline int f(A)"), "{}", run.patch);
    assert!(rows(c, "unverified").is_empty());
}

/// The twin: this reader is `unverified` for a pending ownership row that
/// is no one's fault, and verify accepts its comparison. It publishes, and
/// the summary lists the reader.
#[test]
fn wp584_a_reader_with_only_a_pending_ownership_row_is_accepted() {
    let dep = "#ifdef Y_H
#define DEP_SKIP_Y 1
#endif
#ifndef DEP_SKIP_Y
#include \"missing.h\"
namespace depns { int off(); }
#endif
namespace depns { void consume(int); }
";
    let other = "#define Y_H 1\n#include \"dep/d.h\"\nint main(){return 0;}\n";
    let extra = [("b.cpp", other), ("dep/d.h", dep)];
    let main = "namespace legacy { int spare(){return 1;} }\n";
    let run = migrate("wp584-ownership", main, &extra, "", JUDGED, None);
    let c = control(&run.summary);
    assert_eq!(get_str(c, "stop"), Some("published"), "{c:?}");
    assert!(run.patch.contains("+namespace acme { int spare"), "{}", run.patch);
    assert!(rows(c, "stopped_by_verify_alone").is_empty());
    let [reader] = rows(c, "unverified") else { panic!("{c:?}") };
    assert!(get_str(reader, "main").unwrap().ends_with("/b.cpp"));
    assert_eq!(get_str(reader, "reasons"), Some("ownership"));
    assert_eq!(reader.get("accepted"), Some(&Value::Bool(true)));
}

/// The string of a macro argument changes its spelling with the move. That
/// is accepted, also where the call that takes it depends on a template
/// parameter and its conversion is only decided at instantiation (WP-526).
#[test]
fn wp584_a_string_in_a_dependent_call_changes_with_its_argument() {
    let main = |callee: &str| {
        format!(
            "namespace legacy {{ struct S {{ const char *p; S(const char *q) : p(q) {{}} }}; }}
int rep(const char *, int x) {{ return x; }}
#define ONE(x) rep(#x, x)
template <class HE> int hw(legacy::S s) {{ return s.p[0]; }}
template <class T> struct P {{ int run() {{ return ONE({callee}(legacy::S(\"123\"))); }} }};
int main() {{ return P<int>().run(); }}
"
        )
    };
    for (callee, name) in [("hw<T>", "dependent"), ("hw<int>", "twin")] {
        for (mode, options) in [("engine", JUDGED), ("ladders", LADDERS)] {
            let tag = format!("wp584-string-{name}-{mode}");
            let run = migrate(&tag, &main(callee), &[], "", options, None);
            assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
            assert_eq!(run.code, i32::from(b'1'), "{tag}");
            if mode == "engine" {
                assert_eq!(get_str(control(&run.summary), "stop"), Some("published"));
            }
            let call = format!("{callee}(acme::S(\"123\"))");
            assert!(run.patch.contains(&call), "{tag}: {}", run.patch);
            assert!(!run.patch.contains("using ::acme::S;"), "{tag}: {}", run.patch);
        }
    }
}

/// STATED LIMITS. The macro body opens `legacy` for a helper, and its
/// argument for a function that finds the helper through a directive. The
/// image renames the first opening alone. The ladder loop pins an entity
/// there and publishes a right image, but the kept directive is not in the
/// agreement of the run, so a separate verify refuses it. The control cannot
/// pin and publishes nothing.
#[test]
fn wp584_limit_a_directive_in_a_macro_that_opens_the_source_namespace() {
    let source =
        "#define B(N1) namespace legacy { namespace q2 { inline int dr() { return 5; } } } \
namespace N1 { using namespace q2; inline int gr() { return dr(); } }
B(legacy)
namespace legacy { inline int w() { return 5; } }
int main() { return legacy::gr() - legacy::w(); }
";
    for standard in ["c++17", "c++20", "c++23"] {
        let tag = format!("wp584-directive-{standard}");
        let run = migrate_at(standard, &tag, source, &[], "", JUDGED, None);
        assert_eq!(run.stop(), "rejected", "{standard}");
        assert!(run.patch.is_empty(), "{standard}: {}", run.patch);

        let tag = format!("wp584-directive-pin-{standard}");
        let run = migrate_at(standard, &tag, source, &[], "", &["--site-ladders"], None);
        assert_eq!((run.stop(), run.code), ("refusal_free", 0), "{standard}");
        assert!(run.patch.contains("+namespace acme { inline int w()"), "{}", run.patch);
        let src = run.root.join("src");
        let (store, db) = (run.root.join("store"), src.join("compile_commands.json"));
        let path = |p: &Path| p.to_str().unwrap().to_owned();
        let (code, out, err) = run_slip_env(
            &os(&["parse", "-j", "1", "--db", &path(&db), "--store", &path(&store)]
                .into_iter()
                .chain(["--owned", &path(&src)])
                .collect::<Vec<_>>()),
            None,
        );
        assert_eq!(code, 0, "{out}\n{err}");
        let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap();
        let overlay = get_str(&run.summary, "overlay").unwrap();
        let declared = path(&run.root.join("declared.decl"));
        let mut verify = os(&["verify", "--round", "1", "-j", "1", "--plan", plan]);
        let more = ["--overlay", overlay, "--store", &path(&store), "--declared", &declared];
        verify.extend(os(&more));
        let (code, out, err) = run_slip_env(&verify, None);
        assert_ne!(code, 0, "{standard}: {out}\n{err}");
        assert!(out.contains("stale rule 0 direct 1"), "{standard}: {out}\n{err}");
    }
}

/// KNOWN WRONG, not a wanted result: every mode publishes an image whose
/// program returns 21 for 23. The function reads the characters of the string
/// when the program runs, and the call depends on a template parameter. When
/// a text that the program reads refuses the image (WP-664), the expectation
/// turns round. In the control the value is a constant, and the engine and the
/// ordinary mode refuse it. The ladders keep the old spelling for the string.
#[test]
fn wp584_limit_a_dependent_call_that_reads_a_string_changes_its_value() {
    let main = |constant: &str, result: &str| {
        format!(
            "namespace legacy {{ struct S {{ const char *p; {constant} S(const char *q) : p(q) {{}} }}; }}
{constant} int rep(const char *s, int) {{ int n = 0; while (s[n]) ++n; return n; }}
#define ONE(x) rep(#x, x)
template <class HE> {constant} int hw(legacy::S s) {{ return s.p[0]; }}
template <class T> struct P {{ int run() {{ {result} }} }};
int main() {{ return P<int>().run(); }}
"
        )
    };
    let call = "ONE(hw<T>(legacy::S(\"123\")))";
    let read = main("", &format!("return {call};"));
    let constant = main("constexpr", &format!("constexpr int k = {call}; return k;"));
    for standard in ["c++17", "c++23"] {
        for (mode, options) in [("ordinary", &[][..]), ("ladders", LADDERS), ("engine", JUDGED)] {
            let run = |name: &str, main: &str| {
                let tag = format!("wp584-string-{name}-{mode}-{standard}");
                let (run, values) = migrate_values(standard, &tag, main, &[], "", options, None);
                (run, values.map(|(code, _)| code))
            };
            let (wrong, values) = run("read", &read);
            assert_eq!((wrong.stop(), values), ("refusal_free", [23, 21]), "{mode} {standard}");
            let (control, values) = run("constant", &constant);
            assert_eq!(values, [23, 23], "{mode} {standard}");
            let kept = control.patch.is_empty() || control.patch.contains("using ::acme::S;");
            assert!(kept, "{mode} {standard}: {}", control.patch);
            assert_eq!(control.patch.is_empty(), mode != "ladders", "{mode} {standard}");
        }
    }
}
