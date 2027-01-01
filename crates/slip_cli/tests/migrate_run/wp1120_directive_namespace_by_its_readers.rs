//! WP-1120 (`spec/migrate.md` §2.2, `spec/landed/migrate/WP-1120.md`). Beside residents, a
//! namespace that is found through a using-directive keeps it only for a stayer that one of
//! the directive's own readers declares in that namespace or below it. One that only another
//! file of the run declares there keeps nothing.
use super::conflict_list::{at, items, what};
use super::conflict_resolutions::file;
use super::wp438_judge::run_to_end;
use super::wp571_split::{Run, migrate_limited};
use super::wp636_stays::same_value;
use super::wp1088_directive_under_the_judge::{Item, OPTIONS, judgments, written};
use super::*;

const STANDARDS: [&str; 2] = ["c++20", "c++23"];
/// The default judge, and the digest alone.
const JUDGES: [(&str, &[&str]); 2] = [("default", &["--judged-control"]), ("digest", &OPTIONS)];

type Files<'a> = &'a [(&'a str, &'a str)];

const DEP: (&str, &str) =
    ("dep/dep.h", "#pragma once\nnamespace acme { struct Ref { int n; }; }\n");
const RES: (&str, &str) = ("res.h", "#pragma once\nnamespace neu { struct Resident {}; }\n");
/// `acme::Ref` stays, and the directive is asked what else is found through it.
const BASE: (&str, &str) = (
    "base.h",
    "#pragma once
#include \"dep/dep.h\"
namespace legacy { using acme::Ref; namespace df { struct X { int v = 1; }; } }
",
);
const FIXTURE: (&str, &str) = (
    "fixture.h",
    "#pragma once
namespace legacy { namespace df { namespace test { struct Fixture { int f = 0; }; } } }
",
);
const OTHER: (&str, &str) = (
    "other.cpp",
    "#include \"res.h\"
#include \"fixture.h\"
int other() { return legacy::df::test::Fixture{}.f; }
",
);
const STAY: &str = "stay legacy::df::test::Fixture\n";
const MAIN: &str = "#include \"res.h\"
#include \"base.h\"
using namespace legacy;
int main() { Ref r{1}; df::X x; return r.n - x.v; }
";
const SPELLED_OUT: &str = "int main() { ::neu::Ref r{1}; ::neu::df::X x; return r.n - x.v; }";

/// Ten names below the old namespace, so that the record's sample of what is declared
/// before the directive, which has eight, is full without the stayer.
const NAMES: (&str, &str) = (
    "names.h",
    "#pragma once
namespace legacy { namespace df { namespace p {
struct N1 {}; struct N2 {}; struct N3 {}; struct N4 {}; struct N5 {};
struct N6 {}; struct N7 {}; struct N8 {}; struct N9 {}; struct N10 {};
} } }
",
);

/// The program is published after `judged` judgments of at most `limit`, the compilers give
/// it the same value, and the digest of each reader is the one it had.
fn published(
    tag: &str,
    (judge, options): (&str, &[&str]),
    (limit, judged): (&str, u64),
    main: &str,
    files: Files<'_>,
    steps: &str,
) -> [Run; 2] {
    let options = [options, &["--from", "legacy", "--to", "neu"]].concat();
    STANDARDS.map(|standard| {
        let tag = format!("wp1120-{tag}-{judge}-{standard}");
        let flag = format!("-std={standard}");
        let run = migrate_limited(limit, &[&flag], &tag, main, files, steps, &options);
        let end = (run.stop(), judgments(&run.summary));
        assert_eq!(end, ("refusal_free", judged), "{tag}: {:?}", run.summary);
        same_value(standard, &run.root, &run.summary, 0);
        if judge == "digest" {
            let table = get_field(&run.summary, "digest_table").unwrap();
            let count = |digest| {
                let of = |rows| get_u64(get_field(table, rows).unwrap(), digest).unwrap();
                ["accepted", "undecided", "refused"].map(of).iter().sum::<u64>()
            };
            let units = files.iter().filter(|(path, _)| path.ends_with(".cpp")).count() + 1;
            assert_eq!(count("equal"), units as u64, "{tag}: {table:?}");
        }
        run
    })
}

/// The first image is published, and the lines it writes in `path` are `want`. Nothing but
/// that image is asked about.
fn first(tag: &str, main: &str, files: Files<'_>, steps: &str, want: &[&str]) {
    for judge in JUDGES {
        for run in published(tag, judge, ("1", 1), main, files, steps) {
            assert_eq!(written(&run, "m.cpp"), want, "{tag}: {}", run.patch);
        }
    }
}

/// Nothing is published, and the list is `want`. `judged` has the judgments, of at most
/// `limit`, that each of [`JUDGES`] takes.
fn refused(
    tag: &str,
    (limit, judged): (&str, [u64; 2]),
    main: &str,
    files: Files<'_>,
    steps: &str,
    want: &[Item],
) {
    for ((judge, options), judged) in JUDGES.into_iter().zip(judged) {
        for standard in STANDARDS {
            let root = test_root(&format!("wp1120-{tag}-{judge}-{standard}"));
            let out = root.join("rounds");
            let to = ["--from", "legacy", "--to", "neu", "--rounds-dir", out.to_str().unwrap()];
            let options = [options, &to].concat();
            let (code, said, summary) =
                run_to_end(&root, limit, main, steps, files, (&options, standard), |_| {});
            let end = (code, get_str(&summary, "stop_reason"), judgments(&summary));
            assert_eq!(end, (1, Some("conflicts"), judged), "{tag} {judge}: {said}");
            assert!(!root.join("final.patch").exists(), "{tag} {judge}: {said}");
            let list = json::parse(file(&root, "conflicts.json").as_bytes()).unwrap();
            let of = |item| {
                let ([class, kind, label, _], (file, line, _)) = (what(item), at(item));
                ([class, kind, label], file, line)
            };
            let listed: Vec<_> = items(&list).iter().map(of).collect();
            assert_eq!(listed, want, "{tag} {judge}: {list:?}");
            same_value(standard, &root, &summary, 0);
        }
    }
}

const NO_NAMESPACE: [&str; 3] = ["spelling", "parse_expected_namespace_name", "gap"];

/// (1) The program. `m.cpp` never declares the stayer. Before, its directive was kept, and
/// the first image ended with `expected namespace name`.
#[test]
fn wp1120_a_stayer_that_only_another_file_declares_keeps_no_directive() {
    let files = [DEP, RES, BASE, FIXTURE, OTHER];
    first("program", MAIN, &files, STAY, &["using namespace neu;"]);
}

/// (2) Control. `m.cpp` declares the stayer and finds it through the directive: first of the
/// names there, or after ten others.
#[test]
fn wp1120_a_stayer_that_the_reader_finds_through_the_directive_keeps_it() {
    let found = |line: &str| line.replace("return ", "df::test::Fixture f; return f.f + ");
    let main = found(MAIN).replace("base.h\"\n", "base.h\"\n#include \"fixture.h\"\n");
    let files = [DEP, RES, BASE, FIXTURE, OTHER, NAMES];
    first("found", &main, &files, STAY, &[&found(SPELLED_OUT)]);
    let main = main.replace("#include \"base.h\"", "#include \"names.h\"\n#include \"base.h\"");
    first("found-eleventh", &main, &files, STAY, &[&found(SPELLED_OUT)]);
}

/// (2) Control. `m.cpp` declares the stayer after ten names and does not use it. No sample
/// has it, and only the namespace that is found through the directive tells.
#[test]
fn wp1120_a_stayer_that_the_reader_declares_and_no_sample_has_keeps_the_directive() {
    let main = MAIN
        .replace("#include \"base.h\"", "#include \"names.h\"\n#include \"base.h\"")
        .replace("base.h\"\n", "base.h\"\n#include \"fixture.h\"\n");
    let files = [DEP, RES, BASE, FIXTURE, OTHER, NAMES];
    first("declared", &main, &files, STAY, &[SPELLED_OUT]);
    // The same, where the stayer is in a read-only header.
    let fixture = ("dep/fixture.h", FIXTURE.1);
    let main = main.replace("fixture.h", "dep/fixture.h");
    let other = OTHER.1.replace("fixture.h", "dep/fixture.h");
    let files = [DEP, RES, BASE, fixture, ("other.cpp", &other), NAMES];
    first("declared-read-only", &main, &files, "", &[SPELLED_OUT]);
}

/// Who reads a stayer is asked by what a reader declares and not by file. Both read
/// `fixture.h`, and only `other.cpp` declares something in it.
#[test]
fn wp1120_a_stayer_that_another_reading_of_the_same_file_declares_keeps_no_directive() {
    let fixture = "#pragma once
namespace legacy { namespace df { namespace test {
#ifdef WITH
struct Fixture { int f = 0; };
#endif
} } }
";
    let main = MAIN
        .replace("#include \"base.h\"", "#include \"names.h\"\n#include \"base.h\"")
        .replace("base.h\"\n", "base.h\"\n#include \"fixture.h\"\n");
    let other = format!("#define WITH\n{}", OTHER.1);
    let files = [DEP, RES, BASE, ("fixture.h", fixture), ("other.cpp", &other), NAMES];
    first("reading", &main, &files, STAY, &["using namespace neu;"]);
}

const SHARED: &str = "#pragma once
#include \"res.h\"
#include \"base.h\"
using namespace legacy;
inline int shared() { Ref r{1}; df::X x; return r.n - x.v; }
";
const SHARED_MAIN: &str = "#include \"shared.h\"\nint main() { return shared(); }\n";

/// (3) Known limit, as in WP-1107. The directive is in a header with two readers, and one of
/// them declares the stayer. It is kept for both, and the other has no namespace of the old
/// name. What the run does then is what it did before. Where the first finds the stayer
/// through the directive, the run ends with an item; otherwise the second image is published.
#[test]
fn limit_wp1120_a_stayer_of_one_reader_keeps_a_shared_directive_for_both() {
    let other = "#include \"names.h\"
#include \"fixture.h\"
#include \"shared.h\"
int other() { df::test::Fixture f; return f.f + shared(); }
";
    let item: [Item; 1] = [(NO_NAMESPACE, "shared.h", 4)];
    let files = [DEP, RES, BASE, FIXTURE, NAMES, ("shared.h", SHARED), ("other.cpp", other)];
    refused("shared-found", ("8", [3, 3]), SHARED_MAIN, &files, STAY, &item);

    let other = other.replace("df::test::Fixture f; return f.f + ", "return ");
    let files = [DEP, RES, BASE, FIXTURE, NAMES, ("shared.h", SHARED), ("other.cpp", &other)];
    refused("shared-one", ("1", [1, 1]), SHARED_MAIN, &files, STAY, &item);
    for run in published("shared-two", JUDGES[1], ("8", 2), SHARED_MAIN, &files, STAY) {
        let body = "inline int shared() { ::neu::Ref r{1}; ::neu::df::X x; return r.n - x.v; }";
        assert_eq!(written(&run, "shared.h"), ["using namespace ::neu;", body], "{}", run.patch);
    }
}

/// (4) The stayer is declared in the namespace that is found itself, and `m.cpp` does not
/// declare it. The same where that namespace is nominated in turn, and where the stayer is
/// in the namespace that the directive names.
#[test]
fn wp1120_a_stayer_of_the_namespace_itself_that_no_reader_declares_keeps_no_directive() {
    let fixture =
        "#pragma once\nnamespace legacy { namespace df { struct Fixture { int f = 0; }; } }\n";
    let other = OTHER.1.replace("test::", "");
    let files = [DEP, RES, BASE, ("fixture.h", fixture), ("other.cpp", &other)];
    let steps = "stay legacy::df::Fixture\n";
    first("itself", MAIN, &files, steps, &["using namespace neu;"]);
    let main = MAIN
        .replace("using namespace legacy;\n", "using namespace legacy;\nusing namespace df;\n")
        .replace("df::X", "X");
    first("in-turn", &main, &files, steps, &["using namespace neu;"]);

    let fixture = fixture.replace("namespace df { ", "").replace("}; } }", "}; }");
    let other = other.replace("df::", "");
    let files = [DEP, RES, BASE, ("fixture.h", &fixture), ("other.cpp", &other)];
    first("nominated", MAIN, &files, "stay legacy::Fixture\n", &["using namespace neu;"]);
}

/// (5) The destination has a namespace of the same name with a function of the same name.
/// The call goes through the directive. Whatever is published finds the function that it
/// found before (the program would give 7), and the digest is equal. An image in which
/// another one is found is refused.
#[test]
fn wp1120_the_same_function_is_found_beside_one_of_the_destination() {
    let base = BASE.1.replace("v = 1; };", "v = 1; }; inline int f(int) { return 0; }");
    let call = |argument: &str| MAIN.replace("- x.v", &format!("- x.v + df::f({argument})"));
    let res = |function: &str| {
        format!(
            "#pragma once\nnamespace neu {{ struct Resident {{}}; namespace df {{ {function} }} }}\n"
        )
    };
    // A worse match.
    let other = res("inline int f(const char *) { return 7; }");
    let files = [DEP, ("res.h", &other), ("base.h", &base), FIXTURE, OTHER];
    first("f-worse", &call("1"), &files, STAY, &["using namespace neu;"]);
    // A better match: refused, whatever the number of judgments.
    let other = res("inline int f(long) { return 7; }");
    let files = [DEP, ("res.h", &other), ("base.h", &base), FIXTURE, OTHER];
    let taken: Item = (["collision/binding", "denotes_other", "conflict"], "m.cpp", 4);
    for (limit, tag) in [(("1", [1, 1]), "f-better-1"), (("8", [3, 3]), "f-better-8")] {
        refused(tag, limit, &call("1L"), &files, STAY, &[taken]);
    }
    // The same signature: two definitions of one function.
    let same = res("inline int f(int) { return 7; }");
    let files = [DEP, ("res.h", &same), ("base.h", &base), FIXTURE, OTHER];
    let clash: Item = (["collision/declaration", "sema_redefinition", "conflict"], "base.h", 3);
    for (limit, tag) in [(("1", [1, 1]), "f-same-1"), (("8", [1, 1]), "f-same-8")] {
        refused(tag, limit, &call("1"), &files, STAY, &[clash]);
    }
}

/// (6) Control. Without a resident, the other answers that a namespace of the list gives are
/// not changed: one with a stayer does not wholly move, whoever declares it, so the list does
/// not clear the directive, and the second image has the new name.
#[test]
fn wp1120_without_a_resident_a_stayer_of_another_file_counts_as_before() {
    let base = BASE.1.replace("using acme::Ref; ", "");
    let main = MAIN.replace("Ref r{1}; ", "").replace("r.n", "1");
    let files = [DEP, ("res.h", "#pragma once\n"), ("base.h", &base), FIXTURE, OTHER];
    refused("empty-one", ("1", [1, 1]), &main, &files, STAY, &[(NO_NAMESPACE, "m.cpp", 3)]);
    for run in published("empty-two", JUDGES[1], ("8", 2), &main, &files, STAY) {
        let body = "int main() { ::neu::df::X x; return 1 - x.v; }";
        assert_eq!(written(&run, "m.cpp"), ["using namespace ::neu;", body], "{}", run.patch);
    }
}

/// (7) Control. At block scope any stayer that is found keeps the directive, as before: the
/// program with the directive in the block takes a second image.
#[test]
fn wp1120_a_block_scope_directive_is_decided_as_before() {
    let main = MAIN
        .replace("using namespace legacy;\n", "")
        .replace("main() { ", "main() { using namespace legacy; ");
    let files = [DEP, RES, BASE, FIXTURE, OTHER];
    refused("block-one", ("1", [1, 1]), &main, &files, STAY, &[(NO_NAMESPACE, "m.cpp", 3)]);
    for run in published("block-two", JUDGES[1], ("8", 2), &main, &files, STAY) {
        let line = SPELLED_OUT.replace("main() { ", "main() { using namespace ::neu; ");
        assert_eq!(written(&run, "m.cpp"), [line], "{}", run.patch);
    }
}
