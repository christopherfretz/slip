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
    /// The findings of each reader that a gate rejected, in every round.
    rejected: Vec<Counts>,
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
    let rejected = (rounds.iter().filter_map(|r| r.get("publication")))
        .flat_map(|gate| gate.get("rejected").unwrap().as_array().unwrap())
        .map(|row| members(row, "findings"))
        .collect();
    let frozen = summary.get("frozen_observers").unwrap().as_array().unwrap();
    let frozen = frozen.iter().map(|row| get_str(row, "cause").unwrap().to_owned()).collect();
    End { exits: (exit(&root, standard, None), after), gate, rejected, frozen, out, patch }
}

type Counts = Vec<(String, u64)>;

/// The findings and causes of the one reader the summary names under `key`.
fn named(gate: &Value, key: &str) -> (Counts, Counts) {
    let rows = gate.get(key).unwrap().as_array().unwrap();
    let [row] = rows else { panic!("{key}: {rows:?}") };
    assert!(get_str(row, "main").unwrap().ends_with("m.cpp"), "{row:?}");
    (members(row, "findings"), members(row, "causes"))
}

fn members(row: &Value, key: &str) -> Counts {
    let Some(Value::Object(counts)) = row.get(key) else { panic!("{key}: {row:?}") };
    let count = |(name, n): &(String, Value)| match n {
        Value::Int(n) => (name.clone(), u64::try_from(*n).unwrap()),
        _ => panic!("{name}: {n:?}"),
    };
    counts.iter().map(count).collect()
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

/// The summary and the last lines name a reader only when its image is
/// published. With a policy that keeps everything the site ladders check an
/// image without an edit; the ordinary mode has then nothing to check.
#[test]
fn a_reader_is_named_only_when_its_image_is_published() {
    let main = "namespace legacy { inline int s() { return 7; } }\n\
        int k(int n) { int a[n]; a[0] = 0; return a[0]; }\n\
        int main() { return legacy::s() + k(1); }\n";
    let [ordinary, ladders] = MODES;
    for standard in STANDARDS {
        for ((mode, options), policy, published) in
            [(ordinary, "", true), (ladders, "", true), (ladders, "stay legacy::s\n", false)]
        {
            let tag = format!("published-{published}-{mode}");
            let end = migrate_by_policy(&tag, standard, options, policy, "", main);
            let at = format!("{tag} {standard}: {}\n{}", end.out, end.patch);
            assert_eq!(end.exits, (7, published.then_some(7)), "{at}");
            let rows = end.gate.get("published_not_verified").unwrap().as_array().unwrap();
            assert_eq!(rows.len(), usize::from(published), "{at}");
            assert_eq!(end.out.contains("published, not verified:"), published, "{at}");
            // The count beside the rows is of every reader, as before.
            assert_eq!(get_u64(&end.gate, "unverified"), Some(1), "{at}");
        }
    }
}

/// After the move the call `f(t, 0)` has one more candidate and chooses the
/// same function. The type of that candidate instantiates `g`, so only the
/// image after the move has what `@USE@` names: a definition that a program
/// can reach by its assembler label or by a declaration outside the class.
const CANDIDATE: &str = "@ENTITY@\n\
    namespace acme { template <class T> inline auto g() { @USE@; return 0; }\n\
    template <class T> auto f(T, long) -> decltype(g<T>()) { return 50; } }\n";
const CHOSEN: &str = "#include \"dep/d.h\"\n\
    namespace legacy { struct S {}; inline int f(S, int) { return 7; }\n\
    template <class T> int h(T t) { return f(t, 0); } }\n";
/// Each entity: its name, itself, how `g` names it, and a `main` that
/// returns 50 when the image has it.
const ENTITIES: [(&str, &str, &str, &str); 4] = [
    (
        "label-function",
        "extern \"C\" __attribute__((weak)) int hook();\n\
         template <class T> struct Reg { static int r() __asm__(\"hook\") { return 50; } };",
        "(void)&Reg<T>::r",
        "return hook ? hook() : 7;",
    ),
    (
        "label-variable",
        "extern \"C\" __attribute__((weak)) int hook;\n\
         template <class T> struct Reg { static int r __asm__(\"hook\"); };\n\
         template <class T> int Reg<T>::r = 50;",
        "(void)&Reg<T>::r",
        "return &hook ? hook : 7;",
    ),
    (
        "friend",
        "__attribute__((weak)) int hook(int);\n\
         template <class T> struct Set { friend int hook(int) { return 50; } };",
        "(void)sizeof(Set<T>)",
        "return hook ? hook(0) : 7;",
    ),
    (
        "friend-template",
        "template <class U> __attribute__((weak)) int hook(U);\n\
         template <class T> struct Set { template <class U> friend int hook(U) { return 50; } };",
        "(void)sizeof(Set<T>)",
        "int (*volatile p)(int) = &hook<int>; return p ? p(0) : 7;",
    ),
];

fn one_image(tag: &str, entity: &str, user: &str, body: &str) {
    let dep = CANDIDATE.replace("@ENTITY@", entity).replace("@USE@", user);
    let main = format!("{CHOSEN}int main() {{ int x = legacy::h(legacy::S()); {body} }}\n");
    for standard in ["c++20", "c++23"] {
        for (mode, options) in MODES {
            let end = migrate(&format!("{tag}-{mode}"), standard, options, &dep, &main);
            assert_eq!(end.exits, (7, None), "{tag} {mode} {standard}: {}", end.patch);
            assert_eq!(end.frozen, ["verify_rejected"], "{tag} {mode} {standard}");
            // The ladders' record keeps no row: their judge gives the reader up.
            if options.is_empty() {
                let row = counts(&[("derived_only_post", 1)]);
                assert_eq!(end.rejected, [row], "{tag} {standard}");
            }
        }
    }
}

/// Published before WP-609, 50 for 7.
#[test]
fn a_definition_of_one_image_that_the_program_finds_is_refused() {
    for (name, entity, user, body) in ENTITIES {
        one_image(&format!("found-{name}"), entity, user, body);
    }
}

/// Refused; right in this program, 7 and 7: `main` names the definition and
/// never reaches it, or nothing refers to its label. A definition that one
/// image alone emits changes what the object file defines, and a weak
/// reference or another file can refer to it, as above.
#[test]
fn a_definition_of_one_image_is_refused_also_where_the_program_is_right() {
    for (name, entity, user, body) in ENTITIES {
        let body = format!("if (x == 7) return 7; {body}");
        one_image(&format!("unreached-{name}"), entity, user, &body);
    }
    for (name, entity, user, _) in &ENTITIES[..2] {
        one_image(&format!("unnamed-{name}"), entity, user, "return x;");
    }
}

/// The same move without a label, and with a friend that nothing calls.
#[test]
fn a_definition_of_one_image_that_nothing_can_name_is_published() {
    let plain = "template <class T> struct Reg { static int r() { return 50; } };";
    for (name, entity, user) in
        [("plain", plain, "(void)&Reg<T>::r"), ("uncalled", ENTITIES[2].1, ENTITIES[2].2)]
    {
        let dep = CANDIDATE.replace("@ENTITY@", entity).replace("@USE@", user);
        let main = format!("{CHOSEN}int main() {{ return legacy::h(legacy::S()); }}\n");
        for standard in ["c++20", "c++23"] {
            for (mode, options) in MODES {
                let end = migrate(&format!("{name}-{mode}"), standard, options, &dep, &main);
                assert_eq!(end.exits, (7, Some(7)), "{name} {mode} {standard}: {}", end.out);
            }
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
