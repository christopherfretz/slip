//! Probes for names that declare their entity. Each states what the rule
//! promises and fails on the tree it was written for.
use super::wp463_ladders::{report, rows};
use super::wp571_split::{LADDERS, Run, migrate};
use super::*;

const POLICY: &str = "stay legacy::keep\n";
const REST: &str = "namespace legacy { int other() { return 1; } }\nvoid legacy::keep() { }\n";

/// Every changed file of every image the judge compiled, in order.
fn judged(run: &Run) -> Vec<String> {
    let store = Store::open(&run.root.join("store"), Access::Shared).unwrap();
    let mut out = Vec::new();
    for row in rows(report(&run.summary), "blame") {
        let Some(id) = get_str(row, "overlay") else { continue };
        let id = Digest::from_hex(id).unwrap();
        let image = store.read_object(Object::Overlay, &id).unwrap().unwrap();
        for file in &Overlay::from_bytes(&image).unwrap().files {
            let text = store.read_blob(&file.post.content).unwrap().unwrap();
            out.push(String::from_utf8(text).unwrap());
        }
    }
    out
}

/// One macro body is the declaring head in m.cpp and a use in b.cpp. The use
/// offers the qualifier and the head's refusal does not stop it, so the
/// published image has `namespace legacy { int ::legacy::f() { return 3; } }`.
/// Clang only warns there, GCC rejects it.
fn shared_body(name: &str, header: &str, m: &str, b: &str, written: &str, exit: &str) {
    let fwd =
        format!("namespace legacy {{\n#define BOTH {header} void keep();\nBOTH\n}}\n{written}\n");
    let main = format!(
        "#include \"fwd.h\"\nnamespace legacy {{ {m} int u2(); int uu() {{ return u2(); }} }}\n\
         {REST}int main() {{ return legacy::other() + legacy::uu(){exit}; }}\n"
    );
    let b = format!("#include \"fwd.h\"\nnamespace legacy {{ {b} }}\n");
    let extra = [("fwd.h", fwd.as_str()), ("b.cpp", b.as_str())];
    let run = migrate(&format!("zz-shared-{name}"), &main, &extra, POLICY, LADDERS, None);
    let bad = |text: &str| {
        text.lines().any(|l| {
            l.trim_start_matches('+').starts_with("#define HEAD") && l.contains("::legacy::")
        })
    };
    assert!(!bad(&run.patch), "published: a declaring head has a qualifier:\n{}", run.patch);
    for text in judged(&run) {
        assert!(!bad(&text), "judged: a declaring head has a qualifier:\n{text}");
    }
}

#[test]
fn zz_shared_macro_body_function_head() {
    let (m, b) = ("int HEAD() { return 3; }", "int u2() { return HEAD(); }");
    shared_body("function", "int f();", m, b, "#define HEAD f", "");
}

#[test]
fn zz_shared_macro_body_class_head() {
    let (m, b) = ("HEAD { int a = 3; };", "HEAD *p; int u2() { return 4; }");
    shared_body("class", "struct S;", m, b, "#define HEAD struct S", "");
}

#[test]
fn zz_shared_macro_body_variable_head() {
    let (m, b) = ("int HEAD = 3;", "int u2() { return HEAD; }");
    shared_body("variable", "extern int x;", m, b, "#define HEAD x", "");
}

#[test]
fn zz_shared_macro_body_class_template_head() {
    let m = "template<class T> struct HEAD { int a = 3; };";
    let b = "HEAD<int> *p; int u2() { return 4; }";
    shared_body("template", "template<class T> struct V;", m, b, "#define HEAD V", "");
}

/// A friend function which is defined where it is declared cannot be written
/// with a qualifier in any namespace ([class.friend]/6), yet the judge gets
/// `friend int ::legacy::f() { return 7; }`, twice.
#[test]
fn zz_friend_function_definition_has_no_qualifier() {
    let fwd = "namespace legacy {\n#define BOTH int f(); void keep();\nBOTH\n}\n";
    let main = format!(
        "#include \"fwd.h\"\nnamespace legacy {{ struct K {{ friend int f() {{ return 7; }} }}; }}\n\
         {REST}int main() {{ return legacy::other() + legacy::f(); }}\n"
    );
    let run = migrate("zz-friend-definition", &main, &[("fwd.h", fwd)], POLICY, LADDERS, None);
    for text in judged(&run) {
        assert!(!text.contains("friend int ::legacy::f() {"), "{text}");
    }
}

/// `other` and `second` move without ladders, and moved with ladders before
/// the rule. The one error of the first image stands at no edit, so nothing
/// is pinned and every move of the file is lost.
fn keeps_moving(name: &str, declaration: &str, source: &str, value: &str) {
    let fwd = format!("namespace legacy {{\n#define BOTH {declaration} void keep();\nBOTH\n}}\n");
    let main = format!(
        "#include \"fwd.h\"\nnamespace legacy {{ {source} }}\n{REST}\
         namespace legacy {{ int second() {{ return 0; }} }}\n\
         int main() {{ return legacy::other() + legacy::second() + {value}; }}\n"
    );
    for (mode, options) in [("ordinary", &[][..]), ("ladders", LADDERS)] {
        let tag = format!("zz-moves-{name}-{mode}");
        let run = migrate(&tag, &main, &[("fwd.h", &fwd)], POLICY, options, None);
        assert!(
            run.patch.contains("+namespace acme { int other()"),
            "{tag}: {:?} publishes: {:?}",
            run.stop(),
            run.patch
        );
    }
}

#[test]
fn zz_moves_beside_a_friend_class() {
    let source = "class K { friend struct S; int p = 5; }; struct S { int a() { return K().p; } };";
    keeps_moving("friend-class", "struct S;", source, "legacy::S().a()");
}

#[test]
fn zz_moves_beside_a_friend_function() {
    let source = "class K { friend int f(); int p = 5; }; int f() { return K().p; }";
    keeps_moving("friend-function", "int f();", source, "legacy::f()");
}

#[test]
fn zz_moves_beside_a_friend_class_template() {
    let source = "class K { template<class T> friend struct V; int p = 5; }; \
                  template<class T> struct V { int a = K().p; };";
    keeps_moving("friend-template", "template<class T> struct V;", source, "legacy::V<int>().a");
}

#[test]
fn zz_moves_beside_a_function_template_instantiation() {
    let declaration = "template<class T> int f(T) { return 1; }";
    keeps_moving("instantiation", declaration, "template int f<int>(int);", "legacy::f(1)");
}

#[test]
fn zz_moves_beside_a_function_template_specialization() {
    let declaration = "template<class T> int f(T) { return 1; } template<> int f<int>(int);";
    let source = "template<> int f<int>(int) { return 4; }";
    keeps_moving("specialization", declaration, source, "legacy::f(1)");
}

/// Without ladders. `T` is forward-declared in the opening which also holds
/// the macro body with `keep`. That opening is refused at first and split in
/// the next round, so `T` can move. Main moves it. The refused head pins `T`
/// before the split.
fn neighbour_moves(name: &str, declaration: &str, definition: &str, value: &str, moved: &str) {
    let fwd = format!(
        "namespace legacy {{\n#define BOTH class Str; void keep();\nBOTH\n{declaration}\n}}\n"
    );
    let main = format!(
        "#include \"fwd.h\"\nnamespace legacy {{ class Str {{ }}; {definition} \
         int uu() {{ return {value}; }} }}\n{REST}\
         int main() {{ return legacy::other() + legacy::uu(); }}\n"
    );
    let run =
        migrate(&format!("zz-neighbour-{name}"), &main, &[("fwd.h", &fwd)], POLICY, &[], None);
    assert!(run.patch.contains(moved), "{name}: `{moved}` is not in\n{}", run.patch);
    assert_eq!(get_u64(&run.summary, "pins_added"), Some(1), "{name}");
}

#[test]
fn zz_neighbour_class_moves_without_ladders() {
    let class = "class T { public: int a = 3; };";
    neighbour_moves("class", "class T;", class, "T().a", "namespace acme { class T {");
}

#[test]
fn zz_neighbour_class_template_moves_without_ladders() {
    let class = "template<class X> class T { public: int a = 3; };";
    let moved = "namespace acme { template<class X> class T {";
    neighbour_moves("template", "template<class X> class T;", class, "T<int>().a", moved);
}

#[test]
fn zz_neighbour_enum_moves_without_ladders() {
    let class = "enum class T : int { a = 3 };";
    neighbour_moves(
        "enum",
        "enum class T : int;",
        class,
        "(int)T::a",
        "namespace acme { enum class T",
    );
}

#[test]
fn zz_neighbour_specialization_moves_without_ladders() {
    let class = "template<> struct V<int> { int a = 3; };";
    let moved = "namespace acme { template<> struct V<int> {";
    let declaration = "template<class X> struct V { int a = 1; };";
    neighbour_moves("specialization", declaration, class, "V<int>().a", moved);
}

/// A separate verify run accepts the published image.
fn verified(tag: &str, run: &Run) {
    let src = run.root.join("src");
    let store = run.root.join("verify-store");
    let mut args = os(&["parse", "-j", "1"]);
    for (flag, path) in [
        ("--db", src.join("compile_commands.json")),
        ("--store", store.clone()),
        ("--owned", src.clone()),
        ("--readonly", src.join("dep")),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{tag}: {out}\n{err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim();
    let overlay = get_str(&run.summary, "overlay").unwrap();
    // A name kept by the judge puts its file in the image without an edit,
    // so every file's text is published.
    {
        let from = Store::open(&run.root.join("store"), Access::Shared).unwrap();
        let to = Store::open(&store, Access::Exclusive).unwrap();
        let id = Digest::from_hex(overlay).unwrap();
        let image = from.read_object(Object::Overlay, &id).unwrap().unwrap();
        for file in &Overlay::from_bytes(&image).unwrap().files {
            to.publish_blob(&from.read_blob(&file.post.content).unwrap().unwrap()).unwrap();
        }
        to.publish_object(Object::Overlay, &image).unwrap();
    }
    let path = run.root.join("verify-report.json");
    let mut args = os(&["verify", "--round", "1", "-j", "1", "--plan", plan, "--overlay", overlay]);
    for (flag, path) in [
        ("--store", store),
        ("--declared", run.root.join("declared.decl")),
        ("--report", path.clone()),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: {out}\n{err}\n{}", run.patch);
    wp343_verified(tag, &json::parse(&fs::read(path).unwrap()).unwrap(), &run.patch);
}

/// Not caused by the rule. A constrained template moves and the concept it
/// names stays: the image runs like the source, but a separate verify run
/// reports `derived_changed` for the constraint.
#[test]
fn zz_separate_verify_accepts_a_moved_constraint() {
    let fwd = "namespace legacy {\n#define BOTH template<class T> concept C = sizeof(T) > 0; void keep();\nBOTH\n}\n";
    let main = format!(
        "#include \"fwd.h\"\nnamespace legacy {{ template<C T> int f(T) {{ return 3; }} }}\n{REST}\
         int main() {{ return legacy::other() + legacy::f(1); }}\n"
    );
    let run = migrate("zz-constraint", &main, &[("fwd.h", fwd)], POLICY, &[], None);
    assert!(run.patch.contains("template<::legacy::C T>"), "{}", run.patch);
    verified("zz-constraint", &run);
}
