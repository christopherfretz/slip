//! Review probes for the refuted-editable old-spelling alias.
use super::wp438_judge::run_with_options;
use super::*;

fn facts(tag: &str, root: &Path, result: &Value) -> String {
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let added: Vec<_> = patch.lines().filter(|l| l.starts_with('+') && !l.starts_with("+++")).collect();
    let line = format!(
        "{tag}: stop={:?} alias_count={:?} pins_added={:?} added={added:?}",
        get_str(result, "stop_reason"),
        get_u64(result, "alias_count"),
        get_u64(result, "pins_added"),
    );
    eprintln!("ZZFACT {line}");
    line
}

// The fixture of the WP-530 forwarder-move test as it stands on the base
// (the macro FUN in shared.h, after f's declaration). Run on both trees.
#[test]
fn zz_wp535_wp530_original_fixture_outcome() {
    let root = test_root("zz-wp535-wp530-orig");
    let reader = |shadow: &str| {
        format!(
            "#include \"defs.h\"\nnamespace legacy {{ inline int* h(){{return nullptr;}} }}\n\
             namespace sub {{ namespace acme {{{shadow}}}\n#include \"shared.h\"\n}}\n"
        )
    };
    let declared = root.join("declared");
    let defs = "namespace legacy { inline int pick(int){return 1;} }\n\
                namespace legacy { template<class T> int f(T* x){return pick(*x);} }\n";
    let summary = run_with_options(
        &root,
        "6",
        &reader(""),
        "",
        &[
            ("b.cpp", &reader("int h();")),
            (
                "shared.h",
                "static int* head(){return legacy::h();}\n\
                 #define FUN ::legacy::f\nstatic int use(){return FUN(legacy::h());}\n",
            ),
            ("defs.h", defs),
        ],
        &["--site-ladders", "--passes", "2", "--declared", declared.to_str().unwrap()],
    );
    let f = facts("wp530-original", &root, &summary);
    let _ = f;
}

// A class and a function of one name. acme already holds a function T
// that is visible where the import would be inserted, so an import of
// ::acme::T brings the function too and legacy::T(1) would call it.
#[test]
fn zz_wp535_class_and_function_of_one_name() {
    let rounds = std::env::var("ZZ_JUDGE_ROUNDS").unwrap_or_default();
    for (tag, reader_use, acme_fn) in [
        ("plain", "int v = legacy::T(1);\n", true),
        (
            "stringized",
            "void fail(unsigned);\n#define EXPECT(x) ((x) ? (void)0 : fail(sizeof(#x)))\n\
             void t(){ EXPECT(legacy::T(1)); }\n",
            true,
        ),
        (
            "stringized-nofn",
            "void fail(unsigned);\n#define EXPECT(x) ((x) ? (void)0 : fail(sizeof(#x)))\n\
             void t(){ EXPECT(legacy::T(1)); }\n",
            false,
        ),
    ] {
        let root = test_root(&format!("zz-wp535-classfn-{tag}"));
        let header = format!("{}namespace legacy {{ struct T {{ int n; T(int v):n(v){{}} operator int() const {{ return n; }} }}; }}\n\
                      namespace legacy {{ inline int other(){{return 4;}} }}\n", if acme_fn { "namespace acme { inline int T(int){ return 7; } }\n" } else { "" });
        let reader = format!("#include \"def.h\"\n{reader_use}");
        let declared = root.join("declared");
        let result = run_with_options(
            &root,
            if rounds.is_empty() { "12" } else { rounds.as_str() },
            &reader,
            "",
            &[("def.h", &header), ("b.cpp", &reader)],
            &["--site-ladders", "--declared", declared.to_str().unwrap()],
        );
        facts(&format!("classfn-{tag} judge_rounds={rounds:?}"), &root, &result);
        // A published image must keep moving `other` as the base does: the
        // refuted alias falls to the pin of T (brief test 3), it does not
        // freeze the readers.
        assert_ne!(get_str(&result, "stop_reason"), Some("base_verified"), "{tag}: nothing published");
        let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
        // Published image where legacy::T(1) is read through an import of
        // ::acme::T placed after acme's function T: the call changes.
        let wrong = acme_fn
            && get_u64(&result, "alias_count").unwrap_or(0) > 0
            && patch.contains("using ::acme::T;")
            && !patch.contains("+namespace acme { inline int T");
        assert!(!wrong, "{tag}: an import of ::acme::T published while acme's function T is visible\n{patch}");
            }
}
