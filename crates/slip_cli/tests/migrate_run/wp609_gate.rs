//! What the publication gate says of each reader (WP-609, `spec/migrate.md`
//! §8): beside the pair of rows of a kept using-directive, and in the summary
//! of a reader that is published and not verified. At C++17, C++20 and C++23,
//! in the ordinary mode and with the site ladders.

use super::*;

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
const MODES: [(&str, &[&str]); 2] =
    [("ordinary", &[]), ("ladders", &["--site-ladders", "--judge-rounds", "20"])];

struct End {
    /// The exit value before the move and after; `None` when nothing moves.
    exits: (i32, Option<i32>),
    /// The gate's record of the last round.
    gate: Value,
    /// Why each reader that the run gave up was given up.
    frozen: Vec<String>,
    out: String,
    patch: String,
}

fn exit(root: &Path, standard: &str, image: Option<&Path>) -> i32 {
    let executable = root.join(if image.is_some() { "after" } else { "before" });
    let mut clang = oracle::oracle().link();
    clang.arg(format!("-std={standard}")).arg("-w").arg(root.join("src/m.cpp"));
    if let Some(vfs) = image {
        clang.arg("-ivfsoverlay").arg(vfs);
    }
    let output = clang.arg("-o").arg(&executable).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    proc::program(&executable).status().unwrap().code().expect("the program crashed")
}

/// Migrates `m.cpp`, which can include the read-only `dep/d.h`.
fn migrate(tag: &str, standard: &str, options: &[&str], dep: &str, main: &str) -> End {
    migrate_by_policy(tag, standard, options, "", dep, main)
}

fn migrate_by_policy(
    tag: &str,
    standard: &str,
    options: &[&str],
    policy: &str,
    dep: &str,
    main: &str,
) -> End {
    let root = test_root(&format!("wp609-{tag}-{standard}"));
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    fs::write(src.join("dep/d.h"), dep).unwrap();
    fs::write(src.join("m.cpp"), main).unwrap();
    fs::write(root.join("policy"), policy).unwrap();
    let cdb = write_cdb_standard(&src, oracle::oracle().as_command_word(), &["m.cpp"], standard);
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    args.extend(os(options));
    for (flag, path) in [
        ("--db", cdb),
        ("--owned", src.clone()),
        ("--readonly", src.join("dep")),
        ("--store", root.join("store")),
        ("--policy", root.join("policy")),
        ("--patch", root.join("patch")),
        ("--vfs", root.join("vfs.json")),
        ("--declared", root.join("declared")),
        ("--summary", root.join("summary.json")),
        ("--relative-to", src.clone()),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: {out}\n{err}");
    let patch = fs::read_to_string(root.join("patch")).unwrap_or_default();
    let after =
        (!patch.trim().is_empty()).then(|| exit(&root, standard, Some(&root.join("vfs.json"))));
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let rounds = summary.get("rounds").unwrap().as_array().unwrap();
    let gate = rounds.iter().rev().find_map(|r| r.get("publication")).expect("a gate").clone();
    let frozen = summary.get("frozen_observers").unwrap().as_array().unwrap();
    let frozen = frozen.iter().map(|row| get_str(row, "cause").unwrap().to_owned()).collect();
    End { exits: (exit(&root, standard, None), after), gate, frozen, out, patch }
}

type Counts = Vec<(String, u64)>;

/// The findings and causes of the one reader the summary names under `key`.
fn named(gate: &Value, key: &str) -> (Counts, Counts) {
    let rows = gate.get(key).unwrap().as_array().unwrap();
    let [row] = rows else { panic!("{key}: {rows:?}") };
    assert!(get_str(row, "main").unwrap().ends_with("m.cpp"), "{row:?}");
    let counts = |key| {
        let Some(Value::Object(counts)) = row.get(key) else { panic!("{key}: {row:?}") };
        let count = |(name, n): &(String, Value)| match n {
            Value::Int(n) => (name.clone(), u64::try_from(*n).unwrap()),
            _ => panic!("{name}: {n:?}"),
        };
        counts.iter().map(count).collect()
    };
    (counts("findings"), counts("causes"))
}

fn counts(rows: &[(&str, u64)]) -> Counts {
    rows.iter().map(|&(name, n)| (name.to_owned(), n)).collect()
}

/// The read-only part of `legacy`. `sub::Big` stays, and its conversion
/// function is defined in `m.cpp`.
const STAYS: &str = "#pragma once\n\
    namespace legacy { inline int stays() { return 0; } namespace sub { struct Delta { int v; };\n\
    struct Big { int v; operator Delta() const; }; inline int x() { return 3; } } }\n";
/// After the move the dependent call `w(t, 0)` chooses this one, 50 for 7.
const TAKES_OVER: &str =
    "namespace acme { template <class T, class = void> constexpr int w(T, int) { return 50; } }\n";
/// `using namespace legacy;` is kept for the name of the conversion function,
/// so the image has no directive for the part that moves. Verify then has the
/// pair of rows `removed <using_directive legacy>` and `added
/// <using_directive legacy (the part the rule leaves)>`.
const SPLIT: &str = "#include \"dep/d.h\"\n\
    namespace legacy { struct S {}; inline int moves() { return 1; }\n\
    template <class T> constexpr int w(T, long) { return 7; }\n\
    template <class T> int h(T t) { return w(t, 0); } }\n\
    using namespace legacy;\n\
    namespace legacy { namespace sub { inline int y() { return 3; } } }\n\
    sub::Big::operator sub::Delta() const { return Delta{v}; }\n\
    int go() { return moves() + sub::x() + sub::y(); }\n";
const CALL: &str = "int main() { return go() - 7 + ::legacy::h(::legacy::S()); }\n";
/// The type of `a` has no complete digest: the function is `indeterminate`.
const ARRAY: &str = "int k(int n) { int a[n]; a[0] = 0; return a[0]; }\n\
    int main() { return go() + k(1); }\n";

/// The pair alone does not reject. Verify accepts the reader by outcome; the
/// using-directive is kept and nothing in the reader looks a moved
/// declaration up through it.
#[test]
fn a_reader_with_the_pair_of_a_kept_directive_is_published() {
    for standard in STANDARDS {
        for (mode, options) in MODES {
            let end = migrate(
                &format!("pair-{mode}"),
                standard,
                options,
                STAYS,
                &format!("{SPLIT}{CALL}"),
            );
            assert!(end.patch.contains("\n using namespace legacy;\n"), "{}", end.patch);
            assert_eq!(end.exits, (7, Some(7)), "{mode} {standard}");
            assert_eq!(get_u64(&end.gate, "unverified"), Some(0), "{:?}", end.gate);
            assert!(!end.out.contains("not verified"), "{}", end.out);
        }
    }
}

/// With a changed row beside the pair the reader is rejected: verify does not
/// accept it by outcome, and the changed row is not the pair's.
#[test]
fn a_changed_row_beside_the_pair_rejects() {
    for standard in STANDARDS {
        for (mode, options) in MODES {
            let dep = format!("{STAYS}{TAKES_OVER}");
            let main = format!("{SPLIT}{CALL}");
            let end = migrate(&format!("changed-{mode}"), standard, options, &dep, &main);
            assert_eq!(end.exits, (7, None), "{mode} {standard}: {}", end.patch);
        }
    }
}

/// A reader that is not accepted, and whose only rows that say something
/// changed are the pair, is published: Kiln clears the pair
/// (`verify.findings.nominations_clear`, WP-255). The summary names it.
#[test]
fn a_reader_not_accepted_whose_pair_is_cleared_is_published_and_named() {
    let array = "unsupported TypeView/VariableArray";
    for standard in STANDARDS {
        for (mode, options) in MODES {
            let main = format!("{SPLIT}{ARRAY}");
            let end = migrate(&format!("cleared-{mode}"), standard, options, STAYS, &main);
            assert_eq!(end.exits, (7, Some(7)), "{mode} {standard}");
            assert_eq!(get_u64(&end.gate, "nomination_only"), Some(1), "{:?}", end.gate);
            let (findings, causes) = named(&end.gate, "published_not_verified");
            let expected =
                [("added", 1), ("derived_indeterminate", 1), ("indeterminate", 1), ("removed", 1)];
            assert_eq!(findings, counts(&expected), "{mode} {standard}");
            assert_eq!(causes, counts(&[(array, 2)]), "{mode} {standard}");
            let line = format!(
                "published, not verified: 1 file(s)\n  {}: mismatch added=1 \
                 derived_indeterminate=1 indeterminate=1 removed=1 ({array}: 2)\n",
                get_str(
                    &end.gate.get("published_not_verified").unwrap().as_array().unwrap()[0],
                    "main"
                )
                .unwrap()
            );
            assert!(end.out.contains(&line), "{}\n{line}", end.out);
        }
    }
}

/// The part of `legacy` that moves leaves the using-directive's reach, and the
/// operator of `fb` is found in its place, 50 for 7.
const DIRECTIVE: &str = "struct E {};\n\
    namespace fb { template <class T> bool operator==(const T &, const T &) { return false; } }\n\
    namespace legacy { bool operator==(const E &, const E &) { return true; } int s(); }\n\
    using namespace fb;\n\
    using namespace legacy;\n\
    struct L { E e; bool operator==(const L &) const = default; };\n\
    int main() { return L{} == L{} ? 7 : 50; }\n";

/// The run writes no using-directive for a destination that is declared
/// before the move. The gate refuses the image, which returns 50, and the
/// right move with the directive is lost until WP-647 writes it.
#[test]
fn a_missing_directive_of_a_declared_destination_is_refused() {
    for standard in ["c++20", "c++23"] {
        for (mode, options) in MODES {
            let run = |tag: &str, main: &str| {
                let tag = format!("{tag}-{mode}");
                migrate_by_policy(&tag, standard, options, "stay legacy::s\n", "", main)
            };
            let end = run("declared", &format!("namespace acme {{ struct Z; }}\n{DIRECTIVE}"));
            assert_eq!(end.exits, (7, None), "{mode} {standard}: {}", end.patch);
            assert_eq!(end.frozen, ["verify_rejected"], "{mode} {standard}");
            let twin = run("undeclared", DIRECTIVE);
            assert_eq!(twin.exits, (7, Some(7)), "{mode} {standard}");
            assert!(twin.patch.contains("using namespace ::acme;"), "{}", twin.patch);
        }
    }
}
