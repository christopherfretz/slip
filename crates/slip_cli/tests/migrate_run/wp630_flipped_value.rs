//! WP-630 (`docs/wp/WP-630.md`): a value that a template computes from the moved type
//! changes with the edit, because the read-only dependency already declares something in
//! the destination namespace. In most programs the value is `P<T>`, and a concept `C`
//! reads it through a second variable template `D`.
//!
//! Every program returns another value once all its names are moved, with GCC 13, GCC 14
//! and Clang. The judged engine and the site ladders publish nothing for any of them, and
//! `slip verify` refuses the image that a person would write, but for one. That one the
//! comparison of the emitted code refuses (WP-713):
//! `wp630_a_lost_attempt_that_changes_the_order_of_start_up_is_refused`.
use super::built::with_linker;
use super::emitted_ends::{ORDER, refused};
use super::wp463_ladders::rows;
use super::wp584_compilers::code_at;
use super::wp630_kiln_pin::{ENGINE, LADDERS};
use super::wp630_known_base::{both_gcc, migrated_with};
use super::wp636_stays::{control, first_rejection, refused_an_image};
use super::*;

/// `slip verify` of the program with every `legacy` replaced by `acme`: the verdict, the
/// findings as `kind name` (an undecided row's with its cause), and what the image returns with each compiler, Clang last.
pub(super) fn hand_image(
    others: &[oracle::Subject],
    tag: &str,
    standard: &str,
    source: &str,
    dependency: &str,
) -> (String, Vec<String>, Vec<i32>) {
    let (report, values) = hand_report(others, tag, standard, source, dependency);
    (get_str(&report, "verdict").unwrap().to_owned(), findings_of(&report), values)
}

/// The findings of a report as `kind name`, an undecided row's with its cause.
pub(super) fn findings_of(report: &Value) -> Vec<String> {
    let groups = get_field(report, "findings").and_then(|found| get_field(found, "groups"));
    let findings = groups.and_then(Value::as_array).unwrap().iter();
    let findings = findings.map(|row| {
        let (kind, name) = (get_str(row, "kind").unwrap(), get_str(row, "name").unwrap());
        // Why a row is undecided is part of the finding.
        match get_str(row, "cause").filter(|_| kind == "derived_indeterminate") {
            Some(cause) => format!("{kind} {name}: {cause}"),
            None => format!("{kind} {name}"),
        }
    });
    findings.collect()
}

/// What [`hand_image`] says, with the whole report.
pub(super) fn hand_report(
    others: &[oracle::Subject],
    tag: &str,
    standard: &str,
    source: &str,
    dependency: &str,
) -> (Value, Vec<i32>) {
    image_report(others, tag, standard, [source, &source.replace("legacy", "acme")], dependency)
}

/// The same for an image that is given.
pub(super) fn image_report(
    others: &[oracle::Subject],
    tag: &str,
    standard: &str,
    [source, image]: [&str; 2],
    dependency: &str,
) -> (Value, Vec<i32>) {
    let root = test_root(&format!("wp630-{tag}-hand"));
    let (src, post, store) = (root.join("src"), root.join("post"), root.join("store"));
    for (dir, text) in [(&src, source), (&post, image)] {
        fs::create_dir_all(dir.join("dep")).unwrap();
        fs::write(dir.join("dep/dep.h"), dependency).unwrap();
        fs::write(dir.join("a.cpp"), text).unwrap();
    }
    let edited = post.join("a.cpp");
    let mut values: Vec<_> = others
        .iter()
        .map(|gcc| code_at(standard, &root, with_linker(gcc), &edited).unwrap())
        .collect();
    values.push(clang_runs_standard(standard, &edited, &root.join("program"), None));

    let slip = |command: &[&str], paths: &[(&str, &Path)]| {
        let mut args = os(command);
        for (flag, path) in paths {
            args.extend([(*flag).into(), (*path).into()]);
        }
        run_slip_env(&args, None)
    };
    let cdb = write_cdb_standard(&src, oracle::oracle().as_command_word(), &["a.cpp"], standard);
    let dep = src.join("dep");
    let owned = [("--store", store.as_path()), ("--owned", &src), ("--readonly", &dep)];
    let mut paths = owned.to_vec();
    paths.push(("--db", &cdb));
    let (code, out, err) = slip(&["parse", "-j", "1"], &paths);
    assert_eq!(code, 0, "{tag}: parse: {out}\n{err}");
    let plan = out.lines().find_map(|line| line.strip_prefix("plan ")).unwrap().trim();

    let (rule, declared, existing, report) =
        (root.join("rule"), root.join("declared"), root.join("existing"), root.join("report.json"));
    fs::write(&rule, "relocate legacy => :: acme\nenumerate\n").unwrap();
    let images = [("--root", src.as_path()), ("--post", &post)];
    let mut paths = [owned.as_slice(), &images].concat();
    paths.extend([
        ("--from", rule.as_path()),
        ("--out", &declared),
        ("--existing-list", &existing),
    ]);
    let (_, out, err) = slip(&["declare", "--plan", plan], &paths);
    assert!(declared.exists(), "{tag}: declare: {out}\n{err}");
    let mut paths = [&owned[..1], &images].concat();
    paths.extend([("--declared", declared.as_path()), ("--report", &report)]);
    let (code, out, err) = slip(&["verify", "-j", "1", "--plan", plan], &paths);
    assert!(matches!(code, 0 | 1), "{tag}: verify: {out}\n{err}");

    (json::parse(&fs::read(&report).unwrap()).unwrap(), values)
}

/// A name, the program after the declaration of the type, how the site ladders stop, and
/// the findings that `slip verify` must have for the image written by hand.
type Program<'a> = (&'a str, String, &'a str, &'a [&'a str]);

/// The judged engine refuses the image, and then everything stays: `base_verified`, no
/// edit. `before` and `after` are the values of the program and of the image written by
/// hand. The result is the summary of each run of the engine.
fn nothing_is_published(
    group: &str,
    standards: &[&str],
    [before, after]: [i32; 2],
    dependency: &str,
    programs: &[Program<'_>],
) -> Vec<Value> {
    let gcc = both_gcc();
    let row = |value| vec![value; gcc.len() + 1];
    let mut engine = Vec::new();
    for (name, source, ladders_stop, expected) in programs {
        for standard in standards {
            let tag = format!("flip-{group}-{name}-{standard}");
            for (mode, options, end) in
                [("engine", ENGINE, "base_verified"), ("ladders", LADDERS, ladders_stop)]
            {
                let tag = format!("{tag}-{mode}");
                let (patch, _, summary, values) =
                    migrated_with(&gcc, &tag, standard, options, source, dependency);
                assert_eq!(patch, "", "{tag}: published");
                assert_eq!(get_str(&summary, "stop_reason"), Some(end), "{tag}");
                assert_eq!(values[0], row(before), "{tag}");
                if mode == "engine" {
                    refused_an_image(&tag, &summary);
                    let census = get_field(&summary, "stayer_census").unwrap();
                    assert_eq!(get_u64(census, "movers"), Some(0), "{tag}");
                    engine.push(summary);
                }
            }
            let (verdict, findings, values) = hand_image(&gcc, &tag, standard, source, dependency);
            assert_eq!(values, row(after), "{tag}: the edit changes the value");
            assert_eq!(verdict, "not_verified", "{tag}");
            for finding in *expected {
                assert!(findings.iter().any(|f| f == finding), "{tag}: {finding}: {findings:#?}");
            }
        }
    }
    engine
}

/// The programs with a concept or a constraint.
const CONCEPTS: &[&str] = &["c++20", "c++23"];
const D: &str = "template <class T> constexpr bool D = P<T>;\n";
const C: &str = "template <class T> concept C = D<T>;\n";
/// `C` holds before and after, and only `D` and `P` change.
const MASKED: &str = "template <class T> concept C = D<T> || true;\n";

/// The dependency has a better candidate for the call `hit(T{})` in `acme`, which
/// argument-dependent lookup finds once `Arg` is there. The value of `P<Arg>` changes
/// in each program, and what reads it differs. The finding is the value of `P` itself,
/// also where the concept hides the change.
#[test]
fn wp630_a_candidate_in_the_destination_that_flips_a_value_is_not_published() {
    let _back_out = back_out::back_out();
    let dependency = "namespace dep { struct Base {}; }\nchar hit(...);\n\
                      namespace acme { char (&hit(const dep::Base &))[2]; }\n";
    let program = |uses: &str| {
        format!(
            "#include \"dep/dep.h\"\nnamespace legacy {{ struct Arg : dep::Base {{}}; }}\n\
             {uses}int main() {{ return f(legacy::Arg{{}}); }}\n"
        )
    };
    let p = "template <class T> constexpr bool P = sizeof(hit(T{})) == 1;\n";
    let value = &["derived_changed P<legacy::Arg>::<value>"][..];
    let programs: Vec<Program<'_>> = [
        (
            "if-constexpr",
            [p, D, C].concat(),
            "template <class T> int f(T) { if constexpr (C<T>) return 1; else return 2; }\n",
            "base_verified",
        ),
        (
            "overload",
            [p, D, C].concat(),
            "template <C T> int f(T) { return 1; }\ntemplate <class T> int f(T) { return 2; }\n",
            "base_verified",
        ),
        (
            "default-argument",
            [p, D, C].concat(),
            "template <class T> int f(T, int n = C<T> ? 1 : 2) { return n; }\n",
            "base_verified",
        ),
        (
            "partial",
            [p, D, C].concat(),
            "template <class T, bool = C<T>> struct K { static constexpr int v = 1; };\n\
             template <class T> struct K<T, false> { static constexpr int v = 2; };\n\
             template <class T> int f(T) { return K<T>::v; }\n",
            "base_verified",
        ),
        (
            "masked",
            [p, D, MASKED].concat(),
            "template <C T> int f(T) { return P<T> ? 1 : 2; }\n",
            "base_verified",
        ),
        (
            "nested",
            [p, D, C].concat(),
            "template <class T> concept E = !C<T> || sizeof(T) == 1;\n\
             template <E T> int f(T) { return C<T> ? 1 : 2; }\n",
            "base_verified",
        ),
        (
            "number",
            "template <class T> constexpr int P = sizeof(hit(T{}));\n\
             template <class T> constexpr int D = P<T>;\n\
             template <class T> concept C = D<T> != 0;\n"
                .to_owned(),
            "template <C T> int f(T) { return D<T>; }\n",
            "base_verified",
        ),
    ]
    .into_iter()
    .map(|(name, first, uses, end)| (name, program(&(first + uses)), end, value))
    .collect();
    nothing_is_published("candidate", CONCEPTS, [1, 2], dependency, &programs);
}

/// The dependency specializes `P` for an `acme::Arg` that it only declares, so the moved
/// class becomes the one that is specialized. `slip verify` refuses the image because
/// two classes become one: `legacy::Arg` is gone, and the declared `acme::Arg` is
/// another. No finding names the value of `P`.
#[test]
fn wp630_a_specialization_for_the_destination_that_flips_a_value_is_not_published() {
    let _back_out = back_out::back_out();
    let dependency = "template <class T> constexpr bool P = true;\n\
                      namespace acme { struct Arg; }\n\
                      template <> constexpr bool P<acme::Arg> = false;\n";
    let joined = &["removed legacy::Arg", "changed acme::Arg"][..];
    let programs: Vec<Program<'_>> = [
        ("masked", "template <C T> int f(T) { if constexpr (D<T>) return 1; else return 2; }\n"),
        (
            "variable",
            "template <C T> constexpr int g = D<T> ? 1 : 2;\n\
             template <class T> int f(T) { return g<T>; }\n",
        ),
        (
            "default-template-argument",
            "template <class T, bool B = D<T>> struct K { static constexpr int v = B ? 1 : 2; };\n\
             template <C T> int f(T) { return K<T>::v; }\n",
        ),
    ]
    .into_iter()
    .map(|(name, uses)| {
        let source = format!(
            "#include \"dep/dep.h\"\nnamespace legacy {{ struct Arg {{}}; }}\n{D}{MASKED}{uses}\
             int main() {{ return f(legacy::Arg{{}}); }}\n"
        );
        (name, source, "base_verified", joined)
    })
    .collect();
    nothing_is_published("specialization", CONCEPTS, [1, 2], dependency, &programs);
}

const NOEXCEPT_DEP: &str = "#define NAME(X) X\n\
                            void hit(int);\nnamespace acme { void hit(int) noexcept; }\n\
                            template <int N> struct I { static constexpr int n = N; };\n";

/// The callee is in the argument of a macro, where it is offered in no other spelling.
fn noexcept_program(uses: &str) -> String {
    format!(
        "#include \"dep/dep.h\"\n\
         namespace legacy {{ struct X {{ X() noexcept(noexcept(NAME(hit)(0))) {{}} }}; }}\n\
         {uses}int main() {{ return sizeof(a) / sizeof(int); }}\n"
    )
}

/// The same program with the plain name: the engine writes `::hit`, which is the function
/// of the source, and nothing flips (WP-964).
fn the_path_is_published(name: &str, source: &str, value: i32) {
    let source = source.replace("NAME(hit)", "hit");
    let gcc = both_gcc();
    for standard in CONCEPTS {
        let tag = format!("flip-noexcept-{name}-path-{standard}");
        let (patch, _, summary, values) =
            migrated_with(&gcc, &tag, standard, ENGINE, &source, NOEXCEPT_DEP);
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
        assert!(patch.contains("noexcept(::hit(0))"), "{tag}: {patch}");
        assert_eq!(values, vec![vec![value; gcc.len() + 1]; 2], "{tag}");
    }
}

/// The constructor of the moved class is `noexcept` only in `acme`, where `hit` is
/// another function. A constraint without a name reads that, and the partial
/// specialization fits.
#[test]
fn wp630_a_flipped_noexcept_in_a_constraint_is_not_published() {
    let _back_out = back_out::back_out();
    let source = noexcept_program(
        "template <class T> struct Z { static constexpr int n = 1; };\n\
         template <class T> requires (noexcept(T())) struct Z<T *> {\n\
         static constexpr int n = 2; };\nint a[Z<legacy::X *>::n];\n",
    );
    let findings = [
        "derived_changed Z<legacy::X *>::n::<value>",
        "derived_changed legacy::X::X()::<operands>",
    ];
    the_path_is_published("constraint", &source, 1);
    let programs = [("constraint", source, "base_verified", &findings[..])];
    nothing_is_published("noexcept", CONCEPTS, [1, 2], NOEXCEPT_DEP, &programs);
}

/// The same `noexcept`, read by a function that is not a template, through a dependent
/// variable and an alias template over it. The changed value of `v<int>` refuses the image.
/// The alias `R<int>` was a second changed row at Kiln `3c6aabacdc`, which certified its
/// key. It is undecided since a front-end change between that commit and `d9a3ccf001`,
/// not the later WP-6366 (`docs/wp/WP-802.md`; reported to the front end).
#[test]
fn wp630_a_flipped_noexcept_behind_an_alias_is_not_published() {
    let _back_out = back_out::back_out();
    let source = noexcept_program(
        "constexpr int fx() { return noexcept(legacy::X()) ? 1 : 2; }\n\
         template <class T> constexpr T v = fx();\n\
         template <class T> using R = I<v<T>>;\nint a[R<int>::n];\n",
    );
    let findings = [
        "derived_changed v<int>::<value>",
        "derived_indeterminate bindings in alias R<int>: unaccounted substitution/unaccounted",
    ];
    the_path_is_published("alias", &source, 2);
    let programs = [("alias", source, "base_verified", &findings[..])];
    nothing_is_published("noexcept", CONCEPTS, [2, 1], NOEXCEPT_DEP, &programs);
}

/// The read-only dependency has two candidates for `touch(legacy::Info{})`:
/// `touch(...)` and `candidate` in `legacy`, which stays there and does not fit. Trying
/// it instantiates a class. After the move `legacy` is no longer associated with the
/// call, so the attempt and what it instantiated are gone. The call does not change.
fn lost_attempt(helpers: &str, candidate: &str, uses: &str) -> (String, String) {
    (
        format!(
            "#include \"dep/dep.h\"\nnamespace legacy {{\nstruct Info {{\nint v;\n}};\n}}\n\
             static_assert(sizeof(touch(legacy::Info{{}})) == 4, \"\");\n{uses}"
        ),
        format!("#pragma once\n{helpers}int touch(...);\nnamespace legacy {{\n{candidate}\n}}\n"),
    )
}

/// A candidate whose deduction instantiates `class` and then fails.
fn failing_deduction(class: &str) -> String {
    format!(
        "template <class T, class U> struct with {{ using type = U; }};\n\
         template <class T, int = sizeof({class}<typename with<T, int>::type>)>\n\
         typename T::none touch(const T &);"
    )
}

/// The attempt instantiates `K<int>`, and with it the static member `St<int>::v`, whose
/// initializer writes `n`. Without the attempt `St<long>::v` is instantiated first, so the
/// two are initialized in the other order. The program returns 50 and the image would
/// return 7, with GCC 13, GCC 14 and Clang.
///
/// `slip verify` does not compare the order of start-up. Of the template it misses the
/// failed deduction, one row that the run accepts by its outcome, because the call is the
/// same. Of the function there is no record, and it calls the image `verified`. The
/// comparison of the emitted code sees the order (WP-713), and nothing is published. A
/// later front-end record of the candidates that a call's lookup found will show the lost
/// candidate (WP-695), but not what the trial instantiated.
#[test]
fn wp630_a_lost_attempt_that_changes_the_order_of_start_up_is_refused() {
    let _back_out = back_out::back_out();
    let gcc = both_gcc();
    let row = |value| vec![value; gcc.len() + 1];
    for (candidate, declaration) in [
        ("template", failing_deduction("K")),
        ("function", "int touch(const K<int> &);".to_owned()),
    ] {
        let (source, dependency) = lost_attempt(
            "inline int n = 7;\ntemplate <class T> struct St { static int v; };\n\
             template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 7 : 50);\n\
             template <class T> struct K { char c[&St<T>::v ? 1 : 2]; };\n",
            &declaration,
            "int *b = &St<long>::v;\nint *a = &St<int>::v;\nint z = sizeof(K<int>);\n\
             int main() { return n; }\n",
        );
        for standard in ["c++17", "c++20", "c++23"] {
            for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS)] {
                let tag = format!("start-up-{candidate}-{mode}-{standard}");
                let (patch, _, summary, values) =
                    migrated_with(&gcc, &tag, standard, options, &source, &dependency);
                refused(&tag, &summary, &patch, options, ORDER);
                assert_eq!(values, [row(50), row(50)], "{tag}");
            }
        }
    }
}

/// The twin that is held. The attempt instantiates `Def<int>`, which defines the friend
/// that `seen<int>` detects later. The detection and what it selects are in the digest.
/// The image is WRONG (7 for 50) with clang and with both versions of GCC, and the engine
/// refuses it: `main()` changed. The engine's record gives the place and the key of a row
/// and no name, so the `changed main()` of `slip verify` and the place asserted here are
/// one row, named in two ways. Then `Info` stays, and nothing is published. The source
/// file has an undecided row in every image, also the unedited one, because verify cannot
/// place the instantiation of that friend. No edit reaches the file, so it is `unchanged`
/// (WP-623).
///
/// The derived row that changes is `flag(Tag<int>)`. The deduction of `seen<int>` was a
/// second one until Kiln WP-5745: its failure has no account now, so its row is undecided.
#[test]
fn wp630_a_lost_attempt_that_defines_a_friend_is_not_published() {
    let _back_out = back_out::back_out();
    let (source, dependency) = lost_attempt(
        "template <class T> struct Tag { friend constexpr auto flag(Tag<T>); };\n\
         template <class T> struct Def {\n\
         friend constexpr auto flag(Tag<T>) { return 1; }\nchar c;\n};\n\
         template <class T, int = (flag(Tag<T>{}), 0)> int seen(int) { return 50; }\n\
         template <class T> int seen(...) { return 7; }\n",
        &failing_deduction("Def"),
        "int main() { return seen<int>(0); }\n",
    );
    let standards = &["c++17", "c++20", "c++23"];
    let last = source.lines().count() as u64;
    let programs = [("friend", source, "base_verified", &["changed main()"][..])];
    let engine = nothing_is_published("attempt", standards, [50, 7], &dependency, &programs);
    for summary in &engine {
        let first = first_rejection(summary);
        let expected = [
            "a.cpp: binding",
            "a.cpp: finding: Changed",
            "a.cpp: finding: DerivedChanged",
            "a.cpp: finding: SideEffectUnplaced",
        ];
        assert_eq!(first, expected);
        // The changed place is the call in `main`, the last line.
        let stay = rows(control(summary), "stays").first().unwrap();
        let reader = &rows(stay.get("unpublished").unwrap(), "readers")[0];
        let changed = rows(reader, "rows").iter().filter_map(|row| get_field(row, "evidence"));
        let mut changed = changed.filter(|e| get_str(e, "kind") == Some("Changed"));
        let place = changed.next().and_then(|e| get_field(e, "pre")).unwrap();
        assert_eq!(get_u64(place, "line"), Some(last));
    }
}
