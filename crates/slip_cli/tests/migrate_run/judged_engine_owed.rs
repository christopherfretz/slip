//! What the judged engine owes beside its own tests: the end of a run at a
//! limit, the doubled directive, and that both searches publish one image.
use super::wp463_ladders::{report, rows};
use super::wp571_split::{LADDERS, Run, migrate};
use super::*;

const JUDGED: &[&str] = &["--judged-control"];

fn control(run: &Run) -> &Value {
    report(&run.summary).get("judged_control").unwrap()
}

/// The programs on which both searches converge give the same bytes, so the
/// gate of each accepts the image of the other.
#[test]
fn judged_and_ladder_runs_publish_the_same_image() {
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
        let [judged, ladder] = [("judged", JUDGED), ("ladder", LADDERS)].map(|(mode, options)| {
            migrate(
                &format!("engine-same-{name}-{mode}"),
                main,
                &[("h.h", header)],
                "",
                options,
                None,
            )
        });
        assert!(!judged.patch.is_empty(), "{name}: {:?}", control(&judged));
        assert_eq!(judged.patch, ladder.patch, "{name}");
        assert_eq!(judged.summary.get("sides"), ladder.summary.get("sides"), "{name}");
    }
}

/// Today's output: the destination is named by two directives. Removing one
/// of them is a later step.
#[test]
fn judged_run_writes_a_doubled_using_directive() {
    let main = "namespace legacy { inline int a() { return 1; } }
namespace acme { inline int z() { return 2; } }
using namespace legacy;
using namespace acme;
int main() { return a() * 10 + z(); }
";
    let run = migrate("engine-doubled-directive", main, &[], "", JUDGED, None);
    assert_eq!(get_str(control(&run), "stop"), Some("published"));
    assert!(
        run.patch.contains("+using namespace ::acme;\n using namespace acme;"),
        "{}",
        run.patch
    );
}

/// Two readers select different overloads at one macro site. Each reader is
/// accepted by itself, so only the gate that the ladder loop has too holds
/// back the image: without it the run would publish.
#[test]
fn judged_run_is_held_back_by_the_shared_gate_alone() {
    let header = "#pragma once
namespace legacy { inline int pick(int) { return 1; } inline int pick(double) { return 2; } }
#define CALL(x) legacy::pick(x)
";
    let main = "#include \"h.h\"\nint g();\nint main() { return CALL(1) * 10 + g(); }\n";
    let other = "#include \"h.h\"\nint g() { return CALL(1.0); }\n";
    let extra = [("h.h", header), ("b.cpp", other)];
    let run = migrate("engine-two-overloads", main, &extra, "", JUDGED, None);
    let c = control(&run);
    assert_eq!(get_str(c, "stop"), Some("gate_rejected"), "{c:?}");
    assert!(run.patch.is_empty(), "{}", run.patch);
    let why = c.get("unpublished").unwrap();
    assert!(rows(why, "readers").is_empty(), "{why:?}");
    let [issue] = rows(why, "issues") else { panic!("{why:?}") };
    assert_eq!(get_str(issue, "cause"), Some("spelling"));
}

/// Programs that the ladder loop publishes with a repair or a pin. The
/// engine has neither, so it ends without an image and names the reader.
#[test]
fn judged_run_ends_unpublished_where_the_ladder_loop_repairs() {
    let wrap = "namespace acme { using S = int; }
namespace legacy { struct S { int v; int get() const { return v; } }; int other() { return 0; } }
int main() { return legacy::other(); }
";
    let anchor = [
        (
            "shared.h",
            "namespace legacy { inline int moving() { return 4; } }\nusing namespace legacy;\n",
        ),
        ("dep/anchor.h", "namespace legacy { int anchor(); }\n"),
        (
            "c.cpp",
            "#include \"dep/anchor.h\"
namespace acme { int pick(int); }
int pick(int) { return 0; }
#include \"shared.h\"
int c() { return pick(1); }
",
        ),
    ];
    let main = "#include \"shared.h\"\nint main() { return 0; }\nnamespace legacy { int spare() { return 4; } }\n";
    for (name, main, extra) in [("wrap", wrap, &[][..]), ("anchor", main, &anchor[..])] {
        let run = migrate(&format!("engine-repair-{name}"), main, extra, "", JUDGED, None);
        let c = control(&run);
        assert_eq!(get_str(c, "stop"), Some("rejected"), "{name}: {c:?}");
        assert!(run.patch.is_empty(), "{name}: {}", run.patch);
        assert!(!rows(c.get("unpublished").unwrap(), "readers").is_empty(), "{name}: {c:?}");
    }
}

/// Two readers want the next spelling of the name in the shared header and
/// a third one cannot read it: after its `C`, `::acme::S` is one name. The
/// trial is refused and leaves nothing behind, so the header keeps the
/// control's spelling, the third reader stays accepted, and the step of
/// the other site is still found alone.
#[test]
fn judged_run_undoes_a_step_that_cures_two_readers_and_harms_a_third() {
    let types = "#pragma once
namespace legacy { struct S { int v; }; inline int f() { return 1; } }
struct C { int x; };
";
    let shared = "#include \"s.h\"\ninline int READ(TYPE legacy::S::*) { return 3; }\n";
    let ambiguous = "namespace other { namespace acme { int k(); } }\nusing namespace other;\n";
    let reader = |name: &str| {
        format!(
            "#include \"s.h\"\n{ambiguous}#define TYPE int\n#define READ read_{name}\n#include \"u.h\"\nint {name}() {{ return read_{name}(nullptr); }}\n"
        )
    };
    let (first, second) = (reader("a"), reader("b"));
    let third = "#define TYPE C\n#define READ read_c\n#include \"u.h\"\nint c() { return read_c(nullptr); }\n";
    let main = format!(
        "#include \"s.h\"\n{ambiguous}int a();\nint b();\nint c();\nint main() {{ return legacy::f() * 10 + a() + b() + c(); }}\n"
    );
    let extra =
        [("s.h", types), ("u.h", shared), ("a.cpp", &first), ("b.cpp", &second), ("c.cpp", third)];
    let run = migrate("engine-cures-two-harms-one", &main, &extra, "", JUDGED, None);
    let c = control(&run);
    assert_eq!(get_str(c, "stop"), Some("rejected"), "{c:?}");
    assert!(run.patch.is_empty(), "{}", run.patch);
    let mut states: Vec<_> =
        rows(c, "units").iter().map(|u| get_str(u, "state").unwrap()).collect();
    states.sort_unstable();
    assert!(states.contains(&"refuted"), "{states:?}");
    let mut left: Vec<_> = rows(c.get("unpublished").unwrap(), "readers")
        .iter()
        .map(|r| get_str(r, "main").unwrap().rsplit('/').next().unwrap())
        .collect();
    left.sort_unstable();
    assert_eq!(left, ["a.cpp", "b.cpp"], "{c:?}");
}
