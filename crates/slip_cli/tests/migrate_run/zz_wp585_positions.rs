//! Positions near those that Kiln WP-5520 proves (WP-585).
use super::*;
use std::fs;

const HEAD: &str = "#include \"dep/lookup.h\"
#define CAT0(a,b) a##b
#define CAT(a,b) CAT0(a,b)
namespace legacy::detail {
struct S {};
int f(S) { return 1; }
}
int CAT(marker_,__LINE__);
";
const LOOKUP: &str = "namespace legacy::detail { inline int fixed() { return 0; } }
using namespace legacy;
using namespace detail;
";
const CALLEE: &str = "int check(int v, const char *s) { return s[0] == 'd' ? v : v + 5; }";

/// The patch, verify's report and verify's output of one use `@`.
fn run(tag: &str, callee: &str, statement: &str, options: &[&str]) -> (String, Value, String) {
    let statement = statement.replace('@', "E(detail::f(S{}))");
    let source = format!(
        "{HEAD}{callee}\n#define E(e) check((e), #e)\nint use() {{ {statement} }}\n\
         int main() {{ return use() + marker_8; }}\nnamespace legacy {{ int apart() {{ return 0; }} }}\n"
    );
    let root = test_root(tag);
    let (patch, report, _) = wp343_run_in(
        &root,
        tag,
        &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)],
        &["m.cpp"],
        true,
        None,
        options,
        "c++20",
        &|_, _| (),
    );
    wp343_verified(tag, &report, &patch);
    (patch, report, fs::read_to_string(root.join("verify-output.txt")).unwrap())
}

/// The ordinary run keeps the argument in these positions, although each is an
/// init-statement or a local initializer and the names are respelled by the
/// exact split.
#[test]
fn zz_wp585_positions_the_front_end_does_not_prove_keep_the_argument() {
    let constexpr = format!("constexpr {CALLEE}");
    for (name, callee, statement) in [
        (
            "range_for_init",
            CALLEE,
            "int a[1] = {0}; for (int r = @; int x : a) return r + x; return 0;",
        ),
        (
            "range_for_init_expression",
            CALLEE,
            "int a[1] = {0}; int g = 0; for (g = @; int x : a) return g + x; return 0;",
        ),
        ("if_constexpr_init", CALLEE, "if constexpr (int r = @; true) return r; return 0;"),
        ("braced_local", CALLEE, "int r{@}; return r;"),
        ("array_local", CALLEE, "int r[] = {@}; return r[0];"),
        ("constexpr_callee", &constexpr, "int r = @; return r;"),
    ] {
        let (patch, ..) = run(&format!("zz-kept-{name}"), callee, statement, &[]);
        assert!(!patch.contains("E(::acme"), "{name}: {patch}");
        assert!(patch.contains("+namespace acme { int apart()"), "{name}: {patch}");
    }
}

/// Verify names the function, its file and the count in each control
/// statement, in both modes.
#[test]
fn zz_wp585_verify_names_the_change_in_each_control_statement() {
    for (name, statement) in [
        ("if_init_expression", "int g = 0; if (g = @; g) return g; return 0;"),
        ("if_condition_declaration", "if (int r = @) return r; return 0;"),
        ("switch_init", "switch (int r = @; r) { default: return r; }"),
        ("switch_condition", "switch (@) { case 1: return 1; default: return 6; }"),
        ("switch_condition_declaration", "switch (int r = @) { default: return r; }"),
        ("for_init", "for (int r = @; ;) return r;"),
        ("for_condition_declaration", "for (; int r = @;) return r; return 0;"),
        ("while_condition_declaration", "while (int r = @) return r; return 0;"),
    ] {
        for (mode, options) in
            [("ordinary", &[][..]), ("ladders", &["--site-ladders", "--judge-rounds", "10"][..])]
        {
            let tag = format!("zz-note-{name}-{mode}");
            let (patch, report, output) = run(&tag, CALLEE, statement, options);
            assert!(patch.contains("E(::acme::detail::f(::acme::detail::S{}))"), "{tag}: {patch}");
            let notes: Vec<_> = output
                .lines()
                .filter(|l| l.starts_with("note: stringised argument changed "))
                .collect();
            assert!(
                matches!(notes[..], [n] if n.ends_with("/src/m.cpp use() (1)")),
                "{tag}: {output}"
            );
            let strings = get_field(&report, "strings").unwrap();
            let Some(Value::Array(listed)) = get_field(strings, "listed") else { panic!("{tag}") };
            assert!(
                matches!(&listed[..], [e] if get_str(e, "name") == Some("use()")
                && get_str(e, "file").unwrap().ends_with("/src/m.cpp") && get_u64(e, "count") == Some(1)),
                "{tag}: {listed:?}"
            );
        }
    }
}
