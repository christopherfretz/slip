//! A defaulted `operator==` or `operator<=>` of a local class, at the
//! publication gate (WP-611, `spec/digest.md` §2.2). `g()` returns 7 while the
//! comparison finds the exact operator for two `E`, and 50 when only the
//! template of `fb` is left. What moves or stays decides which one it finds, and nothing but
//! the body of the defaulted member says so. Without a unit for that body
//! each `wrong` run below publishes 50, in the mode it names, and verify
//! accepts it with no row. C++20 and C++23, with the judged engine, with site
//! ladders and without. The engine publishes what the site ladders publish.
//! The exit values were the same with g++-14 and with clang++-19. The other
//! forms of `<=>` are in `verify_wrong_images/wp611.rs`.

use super::wp636_stays::refused_an_image;
use super::*;

const COMPARES: &str = "int g() { using namespace fb; using namespace legacy; struct L { E e; \
     bool operator==(const L&) const = default; }; return L{} == L{} ? 7 : 50; }\n\
     int main() { return g(); }\n";
const E: &str = "struct E { int v; };\n";
const FB: &str =
    "namespace fb { template <class T> bool operator==(const T&, const T&) { return false; } }\n";
const THIRD: &str = "namespace third { inline bool operator==(E, E) { return true; } }\n";
const MOVES: &str = "namespace legacy { inline int moves() { return 0; } }\n";
const EXACT: &str = "namespace legacy { inline bool operator==(E, E) { return true; } }\n";

/// What a run ends with: the program's exit value after the move, `None`
/// where nothing is published, and why the run stopped.
type End = (Option<i32>, &'static str);

const MOVED: End = (Some(7), "refusal_free");
/// Nothing can move in this mode; the gate has nothing to say.
const NOTHING: End = (None, "refusal_free");
/// The gate rejects the reader. Published as 50 before WP-611.
const WRONG: End = (None, "base_verified");
/// The same, by the engine: every mover stays (WP-636).
const REJECTED: End = (None, "base_verified");

/// `text` with the defaulted `==` made a defaulted `<=>`, whose answers are
/// `equal` for true and `less` for false.
fn three_way(text: &str) -> String {
    let order = "std::strong_ordering";
    text.replace("operator==", "operator<=>")
        .replace("bool operator", &format!("{order} operator"))
        .replace("return true", &format!("return {order}::equal"))
        .replace("return false", &format!("return {order}::less"))
        .replace("L{} == L{}", "(L{} <=> L{}) == 0")
        .replace(E, &format!("#include <compare>\n{E}"))
}

struct Case {
    name: String,
    /// `dep/d.h`, which the migration may not edit, and the owned `m.cpp`.
    dep: String,
    main: String,
    policy: &'static str,
    ordinary: End,
    ladders: End,
}

fn cases() -> Vec<Case> {
    let case = |name: &str, dep: &[&str], main: &[&str], policy, ordinary, ladders| Case {
        name: name.to_owned(),
        dep: dep.concat(),
        main: format!("#include \"dep/d.h\"\n{}{COMPARES}", main.concat()),
        policy,
        ordinary,
        ladders,
    };
    let directive = "namespace legacy { using namespace third; }\n";
    let using = "namespace legacy { using third::operator==; }\n";
    let kept = "namespace legacy { int stays(); }\n";
    let mut cases = vec![
        // What leads to the function stays in the old namespace, and the
        // directive in `g()` follows what moves.
        case("directive", &[], &[E, THIRD, FB, MOVES, directive], "", WRONG, WRONG),
        case("directive-dep", &[E, THIRD, FB, directive], &[MOVES], "", WRONG, WRONG),
        case("using", &[], &[E, THIRD, FB, MOVES, using], "", WRONG, MOVED),
        // The ordinary run stops with an error when a reader it gives up
        // uses a using-declaration of a file it may not edit: WP-625.
        case("using-dep", &[E, THIRD, FB, using], &[MOVES], "", (None, "fold_error"), WRONG),
        // The function moves, and the directive stays with what stays.
        case("stayer", &[], &[E, FB, EXACT, kept], "stay legacy::stays\n", NOTHING, WRONG),
        case(
            "stayer-dep",
            &["namespace legacy { struct Dep { int v; }; }\n"],
            &[E, FB, EXACT],
            "",
            NOTHING,
            WRONG,
        ),
        // Right moves of the same program.
        case("alone", &[], &[E, FB, EXACT], "", NOTHING, MOVED),
        case("empty-dep", &["namespace legacy { }\n"], &[E, FB, EXACT], "", NOTHING, MOVED),
        case(
            "exact-dep",
            &[E, EXACT],
            &[FB, "namespace legacy { int moves(); }\n"],
            "",
            MOVED,
            MOVED,
        ),
    ];
    // Three of them with `<=>`; the run of `using` with site ladders is right.
    for name in ["directive", "using", "stayer"] {
        let Some(case) = cases.iter().find(|case| case.name == name) else { panic!("{name}") };
        let Case { name, dep, main, policy, ordinary, ladders } = case;
        cases.push(Case {
            name: format!("three-way-{name}"),
            dep: three_way(dep),
            main: three_way(main),
            policy,
            ordinary: *ordinary,
            ladders: *ladders,
        });
    }
    cases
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

fn run(case: &Case, standard: &str, mode: &str, options: &[&str]) -> (Option<i32>, String) {
    let root = test_root(&format!("defaulted-comparison-{}-{standard}-{mode}", case.name));
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    fs::write(src.join("dep/d.h"), &case.dep).unwrap();
    fs::write(src.join("m.cpp"), &case.main).unwrap();
    fs::write(root.join("policy"), case.policy).unwrap();
    let cdb = write_cdb_standard(&src, oracle::oracle().as_command_word(), &["m.cpp"], standard);
    assert_eq!(exit(&root, standard, None), 7, "{} {standard}", case.name);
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
        ("--summary", root.join("summary.json")),
        ("--relative-to", src.clone()),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let stop = get_str(&summary, "stop_reason").unwrap().to_owned();
    if mode == "engine" && stop != MOVED.1 {
        refused_an_image(&format!("{} {standard}", case.name), &summary);
    }
    assert_eq!(code, i32::from(stop == "fold_error"), "{}: {out}\n{err}", case.name);
    let patch = fs::read_to_string(root.join("patch")).unwrap_or_default();
    let after =
        (!patch.trim().is_empty()).then(|| exit(&root, standard, Some(&root.join("vfs.json"))));
    (after, stop)
}

#[test]
fn a_defaulted_comparison_that_would_select_another_function_is_never_published() {
    let _back_out = back_out::back_out();
    let mut wrong = Vec::new();
    for case in &cases() {
        for standard in ["c++20", "c++23"] {
            let engine = if case.ladders == MOVED { MOVED } else { REJECTED };
            for (mode, options, expected) in [
                ("engine", &["--judged-control"][..], engine),
                ("ladders", &["--site-ladders", "--judge-rounds", "20"], case.ladders),
                ("ordinary", &[], case.ordinary),
            ] {
                let (after, stop) = run(case, standard, mode, options);
                if (after, stop.as_str()) != expected {
                    let name = &case.name;
                    wrong.push(format!(
                        "{name} {standard} {mode}: {after:?} {stop}, not {expected:?}"
                    ));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
