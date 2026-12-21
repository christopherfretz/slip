//! Review probes for WP-514 (old-spelling alias through namespace lookup).
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

const SPLIT: &str = "namespace legacy { struct AttributeSet { static int get(){return 1;} }; }\n\
namespace legacy { namespace Intrinsic { inline int old(){return 1;} } }\n\
namespace legacy { namespace Intrinsic { inline int moved(){return 3;} } }\n";
const STAY: &str = "stay legacy::Intrinsic::old\n";
const USE: &str = "AttributeSet v; int x=AttributeSet::get();\n";

fn run(root: &Path, source: &str, generated: &str, extra: &[(&str, &str)]) -> Value {
    let def = format!("{SPLIT}namespace legacy {{ inline int other(){{return 4;}} }}\n");
    let mut files = vec![("def.h", def.as_str()), ("gen.inc", generated)];
    files.extend_from_slice(extra);
    let rebuilt = root.join("src/gen.inc");
    let opts = vec!["--site-ladders", "--rebuilt", rebuilt.to_str().unwrap()];
    run_with_options(root, "5", &format!("#include \"def.h\"\n{source}"), STAY, &files, &opts)
}

fn dump(tag: &str, root: &Path, result: &Value) {
    let ladder = report(result);
    let mut out = format!("ZZ {tag}: stop={:?}\n", get_str(result, "stop_reason"));
    for r in rows(ladder, "repairs") {
        let skipped: Vec<_> = rows(r, "skipped")
            .iter()
            .map(|s| format!("{}:{}", get_str(s, "kind").unwrap_or("?"), get_str(s, "reason").unwrap_or("?")))
            .collect();
        out.push_str(&format!(
            "  repair kind={:?} path={:?} lo={:?} text={:?} skipped={skipped:?}\n",
            get_str(r, "kind"),
            get_str(r, "path").map(|p| p.rsplit('/').next().unwrap().to_owned()),
            get_u64(r, "lo"),
            get_str(r, "text")
        ));
    }
    out.push_str(&format!(
        "  aliases={} pins={}\n",
        rows(ladder, "aliases").len(),
        rows(ladder, "pins").len()
    ));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    out.push_str(&format!("  patch_bytes={} alias_in_patch={}\n", patch.len(), patch.contains("using ::acme::")));
    eprintln!("{out}");
}

/// Same uneditable text, two readers: one reaches the name through a
/// file-scope directive (complete route), the other includes it inside
/// the old namespace (route_unknown). The alias must not be offered on
/// one reader's evidence while the other's is unknown, and the skip
/// reason must be recorded.
#[test]
fn zz_wp514_mixed_readers_unknown_route_blocks_the_alias() {
    let root = test_root("zz-wp514-mixed");
    let third = "#include \"def.h\"\nnamespace legacy {\n#include \"gen.inc\"\n}\n";
    let result = run(
        &root,
        "using namespace legacy;\n#include \"gen.inc\"\n",
        USE,
        &[("third.cpp", third)],
    );
    dump("mixed", &root, &result);
    let ladder = report(&result);
    assert!(rows(ladder, "aliases").is_empty(), "alias published on mixed evidence");
    for r in rows(ladder, "repairs") {
        let skipped = rows(r, "skipped");
        assert!(
            skipped.iter().any(|s| get_str(s, "kind") == Some("old_spelling_alias")
                && get_str(s, "reason") == Some("route_unknown")),
            "{r:?}"
        );
    }
}

/// Plain unqualified type (no qualifier use) in generated text included
/// inside the old namespace: the brief's first test shape, reduced.
#[test]
fn zz_wp514_plain_type_inside_old_namespace() {
    let root = test_root("zz-wp514-plain");
    let result = run(&root, "namespace legacy {\n#include \"gen.inc\"\n}\n", "AttributeSet v;\n", &[]);
    dump("plain-inside", &root, &result);
}

/// Same single reader, file-scope directive, plain type only.
#[test]
fn zz_wp514_plain_type_file_directive() {
    let root = test_root("zz-wp514-plain-dir");
    let result = run(&root, "using namespace legacy;\n#include \"gen.inc\"\n", "AttributeSet v;\n", &[]);
    dump("plain-directive", &root, &result);
}
