//! Review probes for WP-567 round 2: names Kiln answers `QualifierUnstable`
//! for, whose respelling changes the program.
use super::*;

const MOVER: &str = "namespace legacy { int unrelated() { return 0; } }";

/// Runs the migration of `body` with the read-only header `dep`. Returns the
/// program's result before and after, the added lines, and verify's report.
fn run(tag: &str, dep: &str, body: &str, options: &[&str]) -> (i32, i32, Vec<String>, Value) {
    let source = format!("#include \"dep/dep.h\"\n{body}\n// apart\n// apart\n{MOVER}\n");
    let results = std::cell::Cell::new((0, 0));
    let (patch, report, summary) = wp343_run_image(
        &format!("zz405r2-{tag}"),
        &[("a.cpp", &source), ("dep/dep.h", dep)],
        &["a.cpp"],
        false,
        None,
        options,
        &|src, vfs| {
            let (main, program) = (src.join("a.cpp"), src.join("program"));
            results.set((
                clang_runs_fixture(&main, &program, None),
                clang_runs_fixture(&main, &program, Some(vfs)),
            ));
        },
    );
    let lines: Vec<String> = patch
        .lines()
        .filter(|l| l.starts_with('+') && !l.starts_with("+++"))
        .map(|l| l[1..].to_owned())
        .collect();
    let (before, after) = results.get();
    eprintln!(
        "ZZ405R2 {tag}: before={before} after={after} stop={:?} verdict={:?}\n  lines={lines:#?}\n  report={report:?}",
        get_str(&summary, "stop_reason"),
        get_str(&report, "verdict")
    );
    (before, after, lines, report)
}

/// `cf` is one C-linkage function. `acme` redeclares it with a default
/// argument, so `acme::cf(t)` is valid where `legacy::cf(t)` is not. The whole
/// found set of `legacy::cf` moves; the name must not be written `acme::cf`.
const CF: &str = "#pragma once\nnamespace acme { extern \"C\" int cf(int, int = 3); }\n";
const CF_BODY: &str = "namespace legacy { extern \"C\" int cf(int x, int y) { return x + y; } }\n// apart\n\
    namespace app { template <class T> int f(T t) \
    { if constexpr (requires { legacy::cf(t); }) return 3; else return 4; } }\n\
    int main() { return app::f(1); }";

#[test]
fn zz405r2_c_linkage_default_argument_of_the_target_namespace() {
    for (mode, options) in
        [("plain", &[][..]), ("ladders", &["--site-ladders", "--judge-rounds", "10"][..])]
    {
        let (before, after, _, report) = run(&format!("c-default-{mode}"), CF, CF_BODY, options);
        assert_eq!(before, 4);
        assert_eq!(after, before, "{mode}: {:?}", get_str(&report, "verdict"));
    }
}

/// An overload set given as an argument: with `h(int)` alone the template
/// `call` deduces `T`; with `h(long)` beside it `T` is not deduced
/// ([temp.deduct.call]/6). Moving a part of the set changes the function
/// called. Verify rejects the image and withdraws the file, so its other names
/// do not move either.
#[test]
fn zz405r2_argument_of_a_partly_moving_set() {
    let dep = "#pragma once\nnamespace legacy { inline long h(long) { return 7; } }\n";
    let body = "namespace other { inline int h(double) { return 2; } }\n\
        namespace legacy { inline int h(int) { return 1; } using other::h; }\n// apart\n\
        template <class T> int call(T (*)(T), long) { return 7; }\n\
        int call(int (*)(int), int) { return 8; }\n\
        int main() { return call(legacy::h, 1L); }";
    let (before, after, lines, _) = run("argument-part", dep, body, &[]);
    assert_eq!((before, after), (8, 8));
    assert!(lines.iter().any(|l| l.contains("acme { int unrelated()")), "{lines:?}");
}
