//! WP-420: a closed-world plan extends comparison only with its full
//! observer coverage. The no-selection waiver is reported at the outcome tier.

use slip_model::json::Value;

use super::{Fixture, assert_verdict, declare, get, image, oracle, proc, run_bounded, u64_at};

const PRE: &str = r#"
#include "dep.h"
namespace legacy {
inline int f(int) { return 1; }
#ifdef WITNESS
inline int f(long) { return 2; }
#endif
template <class T> int g(T t) { return f(t); }
}
"#;

const POST: &str = r#"
#include "dep.h"
namespace acme {
#ifdef WITNESS
inline int f(int) { return 1; }
inline int f(long) { return 2; }
#endif
template <class T> int g(T t) { return f(t); }
#ifndef WITNESS
inline int f(int) { return 1; }
#endif
}
"#;

fn install_plan(f: &Fixture, closed_world: bool) -> String {
    let mut args = vec!["plan", "--db", "cdb.json", "--store", "store"];
    if !closed_world {
        args.push("--open-world");
    }
    let out = f.slip(&args);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let id = out.value("plan").unwrap().to_owned();
    assert_eq!(f.plan(&id).closed_world, closed_world);
    assert_eq!(out.value("closed_world"), closed_world.then_some("true"));
    let parse = f.slip(&["parse", "--plan", &id, "--store", "store", "-j", "2"]);
    assert_eq!(parse.code(), Some(0), "{parse:?}");
    id
}

fn outside_client(f: &Fixture, tree: &str, namespace: &str) -> i32 {
    let src = f.write(
        &format!("{tree}/outside.cpp"),
        &format!("#include \"h.h\"\nint main() {{ return {namespace}::g(1); }}\n"),
    );
    let exe = f.path(&format!("{tree}-outside"));
    let mut command = oracle::oracle().link();
    command.args(["-std=c++20", "-o"]).arg(&exe).arg(src);
    let output = run_bounded(command);
    assert_eq!(output.code(), Some(0), "{output:?}");
    run_bounded(proc::built(&exe)).code().unwrap()
}

#[test]
fn wp420_unwitnessed_pattern_with_a_separate_configuration() {
    let f = Fixture::new("wp420-pattern-coverage");
    f.both("dep.h", "inline int f(long) { return 3; }\n");
    f.both("a.cpp", "#include \"h.h\"\n");
    f.write("s/h.h", PRE);
    f.write("post/h.h", POST);
    f.write("s/b.cpp", "#include \"h.h\"\nint use() { return legacy::g(1); }\n");
    f.write("post/b.cpp", "#include \"h.h\"\nint use() { return acme::g(1); }\n");
    let dir = Fixture::text(&f.path("s"));
    f.write("cdb.json", &format!(
        r#"[
            {{"directory": "{dir}", "file": "a.cpp", "command": "clang++ -std=c++20 -c a.cpp"}},
            {{"directory": "{dir}", "file": "b.cpp", "command": "clang++ -std=c++20 -DWITNESS -c b.cpp"}}
        ]"#,
    ));

    assert_eq!(outside_client(&f, "s", "legacy"), 1);
    assert_eq!(outside_client(&f, "post", "acme"), 3);

    let open = install_plan(&f, false);
    let closed = install_plan(&f, true);
    assert_ne!(open, closed);
    assert_eq!(f.plan(&open).observers, f.plan(&closed).observers);

    let mut roots = Vec::new();
    let img = image(&f, &mut roots);
    f.write("rules.txt", "relocate legacy => :: acme\n");
    let mut args = img.clone();
    args.extend(["--owned", "s", "--readonly", "s/dep.h"]);
    let declaration = declare(&f, &closed, "rules.txt", &args);
    assert_eq!(declaration.code(), Some(0), "{declaration:?}");

    let mut args = img;
    args.extend(["--declared", "d.decl"]);
    let a = f.observers(&closed).into_iter().find(|(_, file)| file.ends_with("/a.cpp")).unwrap().0;
    let (out, report) = f.verify_report(&open, &args);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(u64_at(&report, "observers.verified_by_outcome"), 0);
    assert_eq!(get(&report, "closed_world_effective"), &Value::Bool(false));

    let (out, report) = f.verify_report(&closed, &args);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(get(&report, "closed_world_effective"), &Value::Bool(true));
    assert_eq!(get(&report, "world").as_str(), Some("closed"));
    assert!(out.stdout.lines().any(|l| l == "world: closed"), "{}", out.stdout);
    assert_eq!(u64_at(&report, "observers.strict_verified"), 1);
    assert_eq!(u64_at(&report, "observers.verified_by_outcome"), 1);
    assert_eq!(get(&report, "outcome_verdict").as_str(), Some("verified_by_outcome"));
    assert_eq!(get(&report, "patterns.unwitnessed").as_array().unwrap().len(), 1);
    let outcome = &get(&report, "verified_by_outcome").as_array().unwrap()[0];
    assert_eq!(get(outcome, "observer").as_str(), Some(a.to_string().as_str()));
    assert_eq!(u64_at(outcome, "pattern_sites"), 1);

    let mut strict = args.clone();
    strict.push("--strict-patterns");
    let (out, report) = f.verify_report(&closed, &strict);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(get(&report, "closed_world"), &Value::Bool(true));
    assert_eq!(get(&report, "closed_world_effective"), &Value::Bool(false));
    assert_eq!(u64_at(&report, "observers.verified"), 1);
    assert_eq!(u64_at(&report, "observers.verified_by_outcome"), 0);
    assert!(report.get("patterns").is_none());

    let mut partial = args.clone();
    partial.extend(["--only", "a.cpp"]);
    let (out, report) = f.verify_report(&closed, &partial);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(u64_at(&report, "observers.verified_by_outcome"), 0);
    assert_eq!(get(&report, "closed_world_effective"), &Value::Bool(false));
    // §1.1: that the closed world does not hold is said, with the command.
    assert_eq!(get(&report, "world").as_str(), Some("open"));
    let left = get(&report, "world_not_selected");
    assert_eq!((u64_at(left, "count"), u64_at(left, "of")), (1, 2));
    let b = get(left, "first").as_str().unwrap();
    assert!(b.ends_with("/b.cpp"), "{b}");
    let line = format!("open; 1 of 2 command(s) of the database not selected, the first {b}");
    assert!(out.stdout.lines().any(|l| l == format!("world: {line}")), "{}", out.stdout);

    // B's same definition-time set still needs its own comparison: changing
    // the argument selects the other overload in the instantiated pattern.
    f.write("post/b.cpp", "#include \"h.h\"\nint use() { return acme::g(1L); }\n");
    let (out, report) = f.verify_report(&closed, &args);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(get(&report, "outcome_verdict").as_str(), Some("not_verified"));
    let rejected = get(&report, "not_verified").as_array().unwrap();
    assert!(rejected.iter().any(|r| get(r, "main").as_str().unwrap().ends_with("/b.cpp")));
    assert_eq!(u64_at(&report, "observers.strict_verified"), 0);

    // A's provisional relaxation cannot certify an image when the second
    // observer never reaches comparison.
    f.write("post/b.cpp", "#include \"h.h\"\nint use() { return +; }\n");
    let (out, report) = f.verify_report(&closed, &args);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(get(&report, "closed_world_effective"), &Value::Bool(false));
    assert_eq!(u64_at(&report, "observers.strict_verified"), 0);
    assert_eq!(u64_at(&report, "observers.verified_by_outcome"), 0);
}

/// §1.1 and §9.3, WP-420 R1 F2. The existing main-file exemption is
/// still reported with its unwitnessed residue in a strict-patterns run.
#[test]
fn wp420_strict_patterns_preserves_open_main_file_residue() {
    let f = Fixture::new("wp420-strict-main-file");
    f.both("dep.h", "inline int f(long) { return 2; }\n");
    f.write("s/a.cpp", &format!("{PRE}\nint main() {{ return 0; }}"));
    f.write("post/a.cpp", &format!("{POST}\nint main() {{ return 0; }}"));
    f.db(&["a.cpp"]);
    let open = install_plan(&f, false);
    let closed = install_plan(&f, true);

    f.write("rules.txt", "relocate legacy => :: acme\n");
    let mut roots = Vec::new();
    let mut args = image(&f, &mut roots);
    let mut decl_args = args.clone();
    decl_args.extend(["--owned", "s", "--readonly", "s/dep.h"]);
    let decl = declare(&f, &open, "rules.txt", &decl_args);
    assert_eq!(decl.code(), Some(0), "{decl:?}");
    args.extend(["--declared", "d.decl"]);

    let (out, baseline) = f.verify_report(&open, &args);
    assert_verdict(&out, &baseline, "verified");
    assert_eq!(get(&baseline, "patterns.unwitnessed").as_array().unwrap().len(), 1);
    assert_eq!(u64_at(&baseline, "observers.verified_by_outcome"), 0);

    let (out, outcome) = f.verify_report(&closed, &args);
    assert_verdict(&out, &outcome, "not_verified");
    assert_eq!(u64_at(&outcome, "observers.verified_by_outcome"), 1);

    args.push("--strict-patterns");
    let (out, strict) = f.verify_report(&closed, &args);
    assert_verdict(&out, &strict, "verified");
    assert_eq!(get(&strict, "closed_world"), &Value::Bool(true));
    assert_eq!(get(&strict, "closed_world_effective"), &Value::Bool(false));
    for field in ["observers", "patterns", "findings"] {
        assert_eq!(get(&strict, field), get(&baseline, field), "{field}");
    }
}

/// §1.1, WP-420 R1 F3. A missing compile entry is different from an
/// omitted link-only command, even if every surviving observer compares.
#[test]
fn wp420_compile_exclusion_withholds_the_premise() {
    let f = Fixture::new("wp420-excluded-compile-entry");
    f.both("dep.h", "inline int f(long) { return 2; }\n");
    f.both("a.cpp", "#include \"h.h\"\nint main() { return 0; }\n");
    f.write("s/h.h", PRE);
    f.write("post/h.h", POST);
    f.db(&["a.cpp", "gone.cpp"]);
    let out = f.slip(&["plan", "--db", "cdb.json", "--store", "store"]);
    assert_eq!(out.code(), Some(1), "{out:?}");
    let closed = out.value("plan").unwrap().to_owned();
    let plan = f.plan(&closed);
    assert!(plan.closed_world);
    assert_eq!(plan.observers.len(), 1);
    assert_eq!(plan.excluded.len(), 1);
    assert_eq!(plan.excluded[0].reason, slip_model::Reason::MissingFile);
    let out = f.slip(&["parse", "--plan", &closed, "--store", "store", "-j", "2"]);
    assert_eq!(out.code(), Some(0), "{out:?}");

    f.write("rules.txt", "relocate legacy => :: acme\n");
    let mut roots = Vec::new();
    let mut args = image(&f, &mut roots);
    let mut decl_args = args.clone();
    decl_args.extend(["--owned", "s", "--readonly", "s/dep.h"]);
    let decl = declare(&f, &closed, "rules.txt", &decl_args);
    assert_eq!(decl.code(), Some(0), "{decl:?}");
    args.extend(["--declared", "d.decl"]);
    let (out, report) = f.verify_report(&closed, &args);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(get(&report, "closed_world_effective"), &Value::Bool(false));
    assert_eq!(u64_at(&report, "observers.verified_by_outcome"), 0);
    assert_eq!(get(&report, "world").as_str(), Some("open"));
    let line = out.stdout.lines().find(|l| l.starts_with("world: ")).unwrap();
    assert!(
        line.starts_with("world: open; the command of ") && line.contains("gone.cpp left out ("),
        "{line}"
    );
}

/// Actual G-pat output for a gained mover, a lost non-moving source member,
/// and a pinned template that loses a mover. The first test covers a lost
/// mover. Every positive instantiation selects the same ADL overload.
#[test]
fn wp420_witnessed_owned_header_candidates() {
    let before = "inline int f(int) { return 1; }";
    let pattern = "template<class T> int g(T t) { return f(t); }";
    for (name, pre, post, stays) in [
        (
            "gained-mover",
            format!("namespace legacy {{ {pattern} {before} }}"),
            format!("namespace acme {{ {before} {pattern} }}"),
            "",
        ),
        (
            "lost-non-moving",
            format!("namespace legacy {{ {pattern} }}"),
            format!("namespace acme {{ {pattern} }}"),
            "",
        ),
        (
            "stayer-loses-mover",
            format!("namespace legacy {{ {before} {pattern} }}"),
            format!("namespace acme {{ {before} }} namespace legacy {{ {pattern} }}"),
            "kept template <class> int legacy::g(type-parameter-0-0)\n",
        ),
    ] {
        let f = Fixture::new(&format!("wp420-{name}"));
        let mut dep = "inline int f(long) { return 2; }\n\
                       namespace adl { struct S {}; inline int f(S) { return 3; } }\n"
            .to_owned();
        if name == "lost-non-moving" {
            dep.push_str("namespace legacy { inline int f(int) { return 1; } }\n");
        }
        f.both("dep.h", &dep);
        f.write("s/h.h", &format!("#include \"dep.h\"\n{pre}\n"));
        f.write("post/h.h", &format!("#include \"dep.h\"\n{post}\n"));
        let body = "#include \"h.h\"\nint use() { return legacy::g(adl::S{}); }\n";
        f.write("s/a.cpp", body);
        f.write(
            "post/a.cpp",
            &if stays.is_empty() { body.replace("legacy::", "acme::") } else { body.to_owned() },
        );
        f.db(&["a.cpp"]);
        let open = install_plan(&f, false);
        let closed = install_plan(&f, true);
        f.write("rules.txt", &format!("relocate legacy => :: acme\n{stays}"));
        let mut roots = Vec::new();
        let args = image(&f, &mut roots);
        let mut decl_args = args.clone();
        decl_args.extend(["--owned", "s", "--readonly", "s/dep.h"]);
        let decl = declare(&f, &closed, "rules.txt", &decl_args);
        assert_eq!(decl.code(), Some(0), "{name}: {decl:?}");

        let mut args = args;
        args.extend(["--declared", "d.decl"]);
        let (out, report) = f.verify_report(&open, &args);
        assert_verdict(&out, &report, "not_verified");
        let (out, report) = f.verify_report(&closed, &args);
        assert_verdict(&out, &report, "verified");
        assert_eq!(u64_at(&report, "observers.strict_verified"), 1, "{name}");
        assert_eq!(u64_at(&report, "observers.verified_by_outcome"), 0, "{name}");
        assert!(get(&report, "patterns.unwitnessed").as_array().unwrap().is_empty(), "{name}");
    }
}
