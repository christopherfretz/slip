//! Review probes: a created alias over a destination resident must never
//! publish an image whose readers change meaning. Every reader carries its
//! pre-image meaning as a `static_assert`, so a wrong image fails to compile.
use super::wp463_ladders::{report, rows};
use super::wp515::trial;
use super::*;

const OVERLOADS: &str = "namespace acme {constexpr int choose(int){return 2;}}\nnamespace legacy {constexpr int choose(long){return 1;}}";

fn check(tag: &str, reader: &str) -> String {
    let root = test_root(&format!("zz354-{tag}"));
    let body = format!("int a=choose(1L);\n{reader}");
    let result = trial(&root, OVERLOADS, &body, &[]);
    let l = report(&result);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let published = patch.contains("using ::acme::choose;");
    if published {
        wp343_compile_image(
            &format!("zz354-{tag}"),
            &root.join("src"),
            &root.join("vfs.json"),
            &["m.cpp"],
            &patch,
        );
    }
    format!(
        "{tag}: stop={:?} aliases={} published_alias={} widening_count={:?} created_rechecks={:?}",
        get_str(&result, "stop_reason"),
        rows(l, "aliases").len(),
        published,
        get_u64(&result, "widening_count"),
        get_u64(&result, "created_rechecks"),
    )
}

#[test]
fn zz_review354_tmpl() {
    eprintln!(
        "{}",
        check(
            "tmpl",
            "template<class T> constexpr int t(T x){return choose(x);}\nstatic_assert(t(1)==1);"
        )
    );
}

#[test]
fn zz_review354_addr() {
    eprintln!("{}", check("addr", "constexpr auto p=&choose;\nstatic_assert(p(1)==1);"));
}

#[test]
fn zz_review354_qual() {
    eprintln!("{}", check("qual", "static_assert(legacy::choose(1)==1);"));
}

#[test]
fn zz_review354_defarg() {
    eprintln!(
        "{}",
        check("defarg", "constexpr int d(int x=choose(1)){return x;}\nstatic_assert(d()==1);")
    );
}

#[test]
fn zz_review354_braced() {
    eprintln!("{}", check("braced", "constexpr int c=choose({1});\nstatic_assert(c==1);"));
}

#[test]
fn zz_review354_unevaluated() {
    eprintln!("{}", check("unevaluated", "static_assert(sizeof(choose(1))==sizeof(int));"));
}

#[test]
fn zz_review354_char() {
    eprintln!("{}", check("char", "static_assert(choose('a')==1);"));
}

/// A alone under multi-pass (`--passes 3`): the published alias still imports
/// the resident, so its widening must be counted, listed and printed.
#[test]
fn zz_review354_passes() {
    use super::wp438_judge::run_with_options;
    let root = test_root("zz354-passes");
    let header = format!(
        "{OVERLOADS}\nnamespace legacy {{ namespace Intrinsic {{ inline int old(){{return 1;}} }} }}\nnamespace legacy {{ namespace Intrinsic {{ inline int moved(){{return 3;}} }} }}\nnamespace legacy {{ inline int other(){{return 4;}} }}\n"
    );
    let generated = "int z=Intrinsic::old();\nint a=choose(1L);\n".to_string();
    let files = vec![("def.h", header.as_str()), ("gen.inc", generated.as_str())];
    let rebuilt = root.join("src/gen.inc");
    let result = run_with_options(
        &root,
        "5",
        "#include \"def.h\"\nusing namespace legacy;\n#include \"gen.inc\"\n",
        "stay legacy::Intrinsic::old\n",
        &files,
        &["--site-ladders", "--passes", "3", "--rebuilt", rebuilt.to_str().unwrap()],
    );
    let states: Vec<_> = rows(&result, "passes")
        .iter()
        .map(|p| format!("{:?}/{:?}", get_str(p, "state"), get_str(p, "stop")))
        .collect();
    eprintln!(
        "passes: stop={:?} alias_count={:?} created_rechecks={:?} widening_count={:?} passes={states:?}",
        get_str(&result, "stop_reason"),
        get_u64(&result, "alias_count"),
        get_u64(&result, "created_rechecks"),
        get_u64(&result, "widening_count"),
    );
    let aliases = rows(report(&result), "aliases");
    let flagged = aliases
        .iter()
        .flat_map(|a| rows(a, "shadows"))
        .filter(|s| s.get("widening") == Some(&Value::Bool(true)))
        .count();
    eprintln!("passes: alias rows flag {flagged} widening shadow(s)");
    assert_ne!(get_str(&result, "stop_reason"), Some("created_set_not_stable"));
    // The published alias imports the resident: it must be counted and listed.
    assert_eq!(flagged, 1, "{result:?}");
    assert_eq!(get_u64(&result, "widening_count"), Some(1), "{result:?}");
    assert_eq!(rows(&result, "widening").len(), 1, "{result:?}");
    assert_eq!(get_u64(&result, "alias_count"), Some(1), "{result:?}");
}
