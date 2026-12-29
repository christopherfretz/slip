//! WP-903 (`docs/wp/WP-903.md`): what the value that Kiln records for every static variable
//! (Kiln WP-5584) changes for a run.
use super::emitted_images::{clang, compiled_by, gccs};
use super::wp438_judge::run_switched;
use super::wp584_compilers::code_at;
use super::*;

const MODES: [&[&str]; 3] = [&[], &["--site-ladders"], &["--judged-control"]];

/// The macro reads its argument and makes a string of it, so the move writes the argument.
const START: &str = "#define STR(x) (sizeof(x) ? #x : nullptr)\n\
    struct Text { const char *t; int n; };\n\
    struct View { const char *t; int n; constexpr View(const char *s) : t(s), n(3) {} };\n\
    namespace legacy { inline int v = 7; }\n";

/// A limit since the pin of WP-903. The value of a static variable that is not `constexpr` has
/// a unit (`<value>`), which holds the bytes of a string. The rule for a stringized macro
/// argument (`spec/verify.md` §4.4) accepts the changed string in the initializer and does not
/// reach that unit. Nothing is published. At the pin before, each of these moved whole in all
/// three modes with a clang++ database: `namespace acme { inline int v = 7; }`, `STR(acme::v)`
/// and `acme::v` in `main`. With a g++ database the ordinary mode moved each, and the other two
/// `member` alone. That image is right: it differs in the text alone, which no program here reads.
#[test]
fn wp903_known_loss_a_stringized_name_in_a_static_value_is_refused() {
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
                    let last = mode.first().unwrap_or(&"--ordinary");
                    let at = format!("wp903-text-{name}-{}-{standard}{last}", database.name);
                    let root = test_root(&at);
                    let options = [&["--closed-world"], mode].concat();
                    let (_, said, _) = run_switched(
                        &root,
                        "40",
                        &program,
                        "",
                        &[],
                        (&options, standard),
                        |db| compiled_by(db, database.path.to_str().unwrap()),
                        None,
                    );
                    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
                    assert_eq!(patch, "", "{at}: {said}");
                    // The one row that refuses it.
                    let summary = fs::read_to_string(root.join("summary.json")).unwrap();
                    let row = if mode.is_empty() {
                        "\"derived_changed\": 1"
                    } else {
                        "\"kind\": \"DerivedChanged\""
                    };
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
