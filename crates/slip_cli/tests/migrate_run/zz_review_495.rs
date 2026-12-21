//! Review probes for WP-495: ways an entity might end unmoved while counted.
use super::wp438_judge::run_with_options;
use super::*;

fn show(tag: &str, root: &Path, summary: &Value) {
    let census = summary.get("stayer_census").unwrap();
    let sides = summary.get("sides").unwrap();
    let movers = sides.get("movers").unwrap().as_array().unwrap().len();
    let stayers = sides.get("stayers").unwrap().as_array().unwrap().len();
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    eprintln!(
        "ZZ {tag}: stop={:?} census movers={:?} stayers={:?} pct={:?} by_rule={:?} sides={movers}/{stayers}\nZZ {tag} patch:\n{patch}",
        get_str(summary, "stop_reason"),
        get_u64(census, "movers"),
        get_u64(census, "stayers"),
        census.get("moved_pct"),
        census.get("by_rule"),
    );
}

fn case(tag: &str, limit: &str, source: &str, policy: &str, extra: &[(&str, &str)]) -> Value {
    let root = test_root(&format!("zz495-{tag}"));
    let summary = run_with_options(&root, limit, source, policy, extra, &["--site-ladders"]);
    show(tag, &root, &summary);
    summary
}

#[test]
fn zz495_macro_body_declaration() {
    case("macro", "10", "#define DY int y;\nnamespace legacy{int x; DY} namespace legacy{int z;}\n", "stay legacy::x\n", &[]);
}

#[test]
fn zz495_specialization_split() {
    case("spec", "10", "namespace legacy{template<class T> struct A{}; int x;} namespace legacy{template<> struct A<int>{}; int z;}\nint u(){return sizeof(legacy::A<int>);}\n", "stay legacy::x\n", &[]);
}

#[test]
fn zz495_declarations_across_files() {
    case("files", "10", "#include \"t.h\"\nnamespace legacy { int f() { return 1; } }\nint g(){return legacy::f();}\n", "stay legacy::x\n", &[("t.h", "namespace legacy { int f(); int x; }\n")]);
}

#[test]
fn zz495_outside_definition_of_held_root() {
    case("outside", "10", "namespace legacy{int f(); int x;}\nint legacy::f(){return 1;}\nnamespace legacy{int z;}\n", "stay legacy::x\n", &[]);
}

#[test]
fn zz495_friend_declarator() {
    case("friend", "10", "namespace legacy{void f(); int z;}\nstruct S{friend void legacy::f();};\nvoid legacy::f(){}\n", "", &[]);
}

#[test]
fn zz495_judge_rounds_exhausted() {
    case("exhausted", "1", "namespace legacy{int x,y;} namespace legacy{int z;}\n", "stay legacy::x\n", &[]);
}

#[test]
fn zz495_inline_namespace() {
    case("inline", "10", "namespace legacy{inline namespace v1{int x,y;}} namespace legacy{int z;}\n", "stay legacy::x\n", &[]);
}

#[test]
fn zz495_using_keep_with_held_class() {
    case("using-held", "10", "namespace legacy { struct A {void f();}; int x; }\nusing legacy::A;\nvoid A::f() {}\nnamespace legacy{int z;}\n", "stay legacy::x\n", &[]);
}

#[test]
fn zz495_macro_opened_namespace() {
    case("macro-open", "10", "#define BEGIN namespace legacy {\n#define END }\nBEGIN int x,y; END namespace legacy{int z;}\n", "stay legacy::x\n", &[]);
}
