//! WP-903 (`docs/wp/WP-903.md`): what the front end's evaluation of every variable of static
//! storage (Kiln WP-5584) changes for a run.
use super::emitted_images::{Compiler, clang, compiled_by, gccs};
use super::wp438_judge::run_switched;
use super::wp584_compilers::{code_at, published};
use super::*;

const MODES: [&str; 2] = ["--site-ladders", "--judged-control"];
const STAY: &str = "stay legacy::stays\n";

/// `m` is initialized by a `constexpr` function, or constructor, that is defined after it in
/// the same namespace block, and `stays` stays between the two.
const FUNCTION: [&str; 3] =
    ["constexpr int h();\nint m = h();", "constexpr int h() { return 5; }", "m"];
const CONSTRUCTOR: [&str; 3] =
    ["struct C { int v; constexpr C(int); };\nC m(5);", "constexpr C::C(int x) : v(x) {}", "m.v"];
/// The function is defined before `m`.
const EARLY: [&str; 3] = ["constexpr int h() { return 5; }\nint m = h();", "int n = h();", "m"];

fn source([before, behind, read]: [&str; 3]) -> String {
    format!(
        "namespace legacy {{\n{before}\nint stays() {{ return 0; }}\n{behind}\n}}\n\
         int main() {{ return legacy::{read} + legacy::stays(); }}\n"
    )
}

/// The right image: `stays` keeps its namespace, and so the block ends before it.
fn image([before, behind, read]: [&str; 3]) -> String {
    format!(
        "namespace acme {{\n{before}\n}} namespace legacy {{ int stays() {{ return 0; }} }} \
         namespace acme {{\n{behind}\n}}\n\
         int main() {{ return acme::{read} + legacy::stays(); }}\n"
    )
}

/// `file` returns 5 with every compiler.
fn returns_5(at: &str, standard: &str, root: &Path, file: &Path, compilers: &[Compiler]) {
    for compiler in compilers {
        let code = code_at(standard, root, (compiler.build)(), file);
        assert_eq!(code, Some(5), "{at}: {} by {}", file.display(), compiler.name);
    }
}

/// A limit since the pin of WP-903. The front end evaluates `m` again at the end of the
/// outermost namespace block, as Clang does, and there the function is defined. In the image
/// the block ends before `stays`, so `m` has no value there, and its unit `value`
/// (`spec/digest-kinds.md` §11.3) differs. With a database that names g++ the image was
/// published before, and it is right: g++ evaluates `m` at the end of the unit, and all
/// compilers give 5. With one that names Clang the run held it back before too, because `m`
/// goes from `.data` to `.bss`.
///
/// Where the function is defined before `m`, the same split is published.
#[test]
fn wp903_known_loss_a_split_block_before_a_later_constexpr_definition_is_held() {
    let _back_out = back_out::back_out();
    let databases: Vec<_> = gccs("a variable whose constexpr function is defined later")
        .into_iter()
        .chain([clang()])
        .collect();
    let compilers: Vec<_> = gccs("the values of the image").into_iter().chain([clang()]).collect();
    for (name, program, lost) in
        [("function", FUNCTION, true), ("constructor", CONSTRUCTOR, true), ("early", EARLY, false)]
    {
        for standard in ["c++17", "c++23"] {
            for database in &databases {
                for mode in MODES {
                    let at = format!("wp903-split-{name}-{}-{standard}{mode}", database.name);
                    let root = test_root(&at);
                    let options = ["--closed-world", mode];
                    let (code, said, summary) = run_switched(
                        &root,
                        "40",
                        &source(program),
                        STAY,
                        &[],
                        (&options, standard),
                        |db| compiled_by(db, database.path.to_str().unwrap()),
                        None,
                    );
                    assert_eq!(code, 0, "{at}: {said}");
                    returns_5(&at, standard, &root, &root.join("src/m.cpp"), &compilers);
                    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
                    let stop = get_str(&summary, "stop_reason");
                    if !lost {
                        assert_eq!(stop, Some("refusal_free"), "{at}: {said}");
                        assert!(patch.contains("namespace acme"), "{at}: {patch}");
                        returns_5(&at, standard, &root, &published(&root), &compilers);
                        continue;
                    }
                    assert_eq!((stop, &*patch), (Some("base_verified"), ""), "{at}: {said}");
                    if mode == "--judged-control" {
                        let why = if database.name == "clang" {
                            "`.data` became `.bss`"
                        } else {
                            "`acme::m::<value>`"
                        };
                        assert!(said.contains(why), "{at}: {said}");
                    }
                    let by_hand = root.join("by_hand.cpp");
                    fs::write(&by_hand, image(program)).unwrap();
                    returns_5(&at, standard, &root, &by_hand, &compilers);
                }
            }
        }
    }
}
