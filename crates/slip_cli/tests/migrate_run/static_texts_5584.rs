//! WP-903 (`docs/wp/WP-903.md`): what the value that Kiln records for every static variable
//! (Kiln WP-5584) changes for a run.
use super::emitted_images::{clang, compiled_by, gccs};
use super::one_pass::by_digest;
use super::unplaced_ends::published_right;
use super::wp438_judge::run_switched;
use super::wp584_compilers::code_at;
use super::*;

const MODES: [&str; 2] = ["--site-ladders", "--judged-control"];

/// The macro reads its argument and makes a string of it, so the move writes the argument.
const START: &str = "#define STR(x) (sizeof(x) ? #x : nullptr)\n\
    struct Text { const char *t; int n; };\n\
    struct View { const char *t; int n; constexpr View(const char *s) : t(s), n(3) {} };\n\
    namespace legacy { inline int v = 7; }\n";

/// The value of a static variable that is not `constexpr` has a unit (`<value>`), which holds
/// the bytes of a string. The rule for a stringized macro argument (`spec/verify.md` §4.4)
/// accepts the changed string in the initializer and does not reach that unit. So the site
/// ladders publish nothing, a known loss since the pin of WP-903. The one pass publishes:
/// the digest is equal but for the text, which no program here reads, and the unit has no
/// known place (`spec/landed/migrate/WP-1104.md`).
#[test]
fn wp1104_a_stringized_name_in_a_static_value_moves_in_the_one_pass() {
    let _judge = by_digest();
    let databases: Vec<_> =
        gccs("a stringized name in a static value").into_iter().chain([clang()]).collect();
    for (name, declaration, read) in [
        ("pointer", "static const char *const s = STR(legacy::v);", "s"),
        ("array", "static const char *const s[] = {STR(legacy::v), \"b\"};", "s[0]"),
        ("struct", "static const Text s = {STR(legacy::v), 3};", "s.t"),
        ("class", "static const View s = STR(legacy::v);", "s.t"),
        ("member", "struct M { static inline const char *const s = STR(legacy::v); };", "M::s"),
    ] {
        let program =
            format!("{START}{declaration}\nint main() {{ return {read} ? legacy::v : 1; }}\n");
        for standard in ["c++17", "c++23"] {
            for database in &databases {
                for mode in MODES {
                    let at = format!("wp903-text-{name}-{}-{standard}{mode}", database.name);
                    let root = test_root(&at);
                    let (_, said, _) = run_switched(
                        &root,
                        "40",
                        &program,
                        "",
                        &[],
                        (&[mode], standard),
                        |db| compiled_by(db, database.path.to_str().unwrap()),
                        None,
                    );
                    if mode == "--judged-control" {
                        let moved = |sign, name| {
                            let lines = program.lines().filter(|line| line.contains("legacy"));
                            lines.map(move |line| format!("{sign}{}", line.replace("legacy", name)))
                        };
                        let patch: Vec<_> =
                            moved("-", "legacy").chain(moved("+", "acme")).collect();
                        let patch: Vec<_> = patch.iter().map(String::as_str).collect();
                        published_right((&at, &root), standard, "m.cpp", &patch, 7);
                        continue;
                    }
                    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
                    assert_eq!(patch, "", "{at}: {said}");
                    // The one row that refuses it.
                    let summary = fs::read_to_string(root.join("summary.json")).unwrap();
                    let row = "\"kind\": \"DerivedChanged\"";
                    assert!(summary.contains(row), "{at}: {summary}");
                    // The right image.
                    let by_hand = root.join("by_hand.cpp");
                    fs::write(&by_hand, program.replace("legacy", "acme")).unwrap();
                    for file in [root.join("src/m.cpp"), by_hand] {
                        for compiler in &databases {
                            let code = code_at(standard, &root, (compiler.build)(), &file);
                            assert_eq!(code, Some(7), "{at}: {}", compiler.name);
                        }
                    }
                }
            }
        }
    }
}
