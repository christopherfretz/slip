//! WP-579: names that declare their entity, in sites which another file or
//! another round reads differently, and the moves the rule costs. Every
//! program runs at C++20 and at C++23.
use super::wp463_ladders::{report, rows};
use super::wp571_split::{LADDERS, Run, migrate_at};
use super::*;

const STANDARDS: [&str; 2] = ["c++20", "c++23"];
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

/// One macro body is the declaring head in m.cpp and a use in b.cpp. The site
/// takes no qualifier from the use, else the image has
/// `namespace legacy { int ::legacy::f() { return 3; } }`. Clang only warns
/// there, GCC rejects it.
fn shared_body(name: &str, header: &str, m: &str, b: &str, written: &str) {
    let fwd =
        format!("namespace legacy {{\n#define BOTH {header} void keep();\nBOTH\n}}\n{written}\n");
    let main = format!(
        "#include \"fwd.h\"\nnamespace legacy {{ {m} int u2(); int uu() {{ return u2(); }} }}\n\
         {REST}int main() {{ return legacy::other() + legacy::uu(); }}\n"
    );
    let b = format!("#include \"fwd.h\"\nnamespace legacy {{ {b} }}\n");
    let extra = [("fwd.h", fwd.as_str()), ("b.cpp", b.as_str())];
    let bad = |text: &str| {
        text.lines().any(|l| {
            l.trim_start_matches('+').starts_with("#define HEAD") && l.contains("::legacy::")
        })
    };
    for std in STANDARDS {
        let tag = format!("wp579-shared-{name}-{std}");
        let run = migrate_at(std, &tag, &main, &extra, POLICY, LADDERS, None);
        assert!(!bad(&run.patch), "{tag}: published a qualified head:\n{}", run.patch);
        for text in judged(&run) {
            assert!(!bad(&text), "{tag}: judged a qualified head:\n{text}");
        }
        // The use cannot be qualified either. An unqualified one which finds
        // nothing pins its function, and the rest moves. `struct S *p;`
        // declares another class instead, so nothing is published.
        let moved = run.patch.contains("+namespace acme { int other()");
        assert_eq!(moved, name != "class", "{tag}: {:?}: {}", run.stop(), run.patch);
        if name == "class" {
            assert_eq!((run.stop(), run.patch.as_str()), ("reader_not_accepted", ""), "{tag}");
        } else if name != "template" {
            assert!(run.patch.contains("int uu() { return ::legacy::u2(); }"), "{tag}");
        }
    }
}

#[test]
fn wp579_shared_macro_body_function_head() {
    let (m, b) = ("int HEAD() { return 3; }", "int u2() { return HEAD(); }");
    shared_body("function", "int f();", m, b, "#define HEAD f");
}

#[test]
fn wp579_shared_macro_body_class_head() {
    let (m, b) = ("HEAD { int a = 3; };", "HEAD *p; int u2() { return 4; }");
    shared_body("class", "struct S;", m, b, "#define HEAD struct S");
}

#[test]
fn wp579_shared_macro_body_variable_head() {
    let (m, b) = ("int HEAD = 3;", "int u2() { return HEAD; }");
    shared_body("variable", "extern int x;", m, b, "#define HEAD x");
}

#[test]
fn wp579_shared_macro_body_class_template_head() {
    let m = "template<class T> struct HEAD { int a = 3; };";
    let b = "HEAD<int> *p; int u2() { return 4; }";
    shared_body("template", "template<class T> struct V;", m, b, "#define HEAD V");
}

/// The same through a macro argument: a list file which one file reads as
/// definitions and the other as uses.
#[test]
fn wp579_shared_list_file_function_head() {
    let fwd = "namespace legacy {\n#define BOTH int f(); void keep();\nBOTH\n}\n";
    let main = format!(
        "#include \"fwd.h\"\n#define ITEM(name) int name() {{ return 3; }}\n\
         namespace legacy {{\n#include \"list.def\"\nint u2(); int uu() {{ return u2(); }} }}\n\
         {REST}int main() {{ return legacy::other() + legacy::uu(); }}\n"
    );
    let b = "#include \"fwd.h\"\n#define ITEM(name) int u2() { return name(); }\n\
             namespace legacy {\n#include \"list.def\"\n}\n";
    let extra = [("fwd.h", fwd), ("list.def", "ITEM(f)\n"), ("b.cpp", b)];
    for std in STANDARDS {
        let tag = format!("wp579-shared-list-{std}");
        let run = migrate_at(std, &tag, &main, &extra, POLICY, LADDERS, None);
        for text in judged(&run).iter().chain([&run.patch]) {
            assert!(!text.contains("ITEM(::legacy::f)"), "{tag}: {text}");
        }
    }
}

/// The macro body is the first declaration in m.cpp. Kiln gives such a name no
/// row, so its place comes from the declaration's extent.
#[test]
fn wp579_shared_macro_body_first_declaration() {
    let main = format!(
        "#include \"fwd.h\"\nnamespace legacy {{\n#define BOTH void keep(); int HEAD() {{ return 3; }}\n\
         BOTH\n}}\nnamespace legacy {{ int u2(); int uu() {{ return u2(); }} }}\n\
         {REST}int main() {{ return legacy::other() + legacy::uu(); }}\n"
    );
    let b = "#include \"fwd.h\"\nnamespace legacy {\n#define TWO void keep(); int f();\nTWO\n}\n\
             namespace legacy { int u2() { return HEAD(); } }\n";
    let extra = [("fwd.h", "#define HEAD f\n"), ("b.cpp", b)];
    for std in STANDARDS {
        for (mode, options) in [("ordinary", &[][..]), ("ladders", LADDERS)] {
            let tag = format!("wp579-shared-first-{mode}-{std}");
            let run = migrate_at(std, &tag, &main, &extra, POLICY, options, None);
            assert!(run.patch.contains("+namespace acme { int other()"), "{tag}: {}", run.patch);
            if mode == "ladders" {
                for text in judged(&run) {
                    assert!(!text.contains("HEAD ::legacy::f"), "{tag}: {text}");
                }
            }
            assert!(!run.patch.contains("HEAD ::legacy::f"), "{tag}: {}", run.patch);
        }
    }
}

/// `T (x);` in a file read twice: a declaration of `x` in m.cpp, a call in
/// b.cpp. The site is covered when Kiln has a row for the declaration, which
/// is not so for a first one (docs/wp/WP-579.md, limits).
#[test]
fn wp579_an_ambiguous_statement_in_a_shared_file() {
    let b = "namespace legacy {\n#define BOTH extern int x; void keep();\nBOTH\n}\n\
             namespace legacy { void T(int) { } void g() {\n#include \"list.inc\"\n} }\n";
    for (name, first) in [("first", ""), ("again", "extern int x; ")] {
        let main = format!(
            "namespace legacy {{ {first}void keep(); }}\nnamespace legacy {{ using T = int;\n\
             #include \"list.inc\"\n}}\n{REST}int main() {{ return legacy::other() + legacy::x; }}\n"
        );
        let extra = [("list.inc", "T (x);\n"), ("b.cpp", b)];
        for std in STANDARDS {
            let tag = format!("wp579-ambiguous-{name}-{std}");
            let run = migrate_at(std, &tag, &main, &extra, POLICY, LADDERS, None);
            let qualified = |text: &String| text.contains("(::legacy::x);");
            assert_eq!(judged(&run).iter().any(qualified), name == "first", "{tag}");
            assert!(!qualified(&run.patch), "{tag}: {}", run.patch);
        }
    }
}

/// A friend function which is defined where it is declared cannot be written
/// with a qualifier in any namespace ([class.friend]/6).
#[test]
fn wp579_friend_function_definition_has_no_qualifier() {
    let fwd = "namespace legacy {\n#define BOTH int f(); void keep();\nBOTH\n}\n";
    let main = format!(
        "#include \"fwd.h\"\nnamespace legacy {{ struct K {{ friend int f() {{ return 7; }} }}; }}\n\
         {REST}int main() {{ return legacy::other() + legacy::f(); }}\n"
    );
    for std in STANDARDS {
        let tag = format!("wp579-friend-definition-{std}");
        let run = migrate_at(std, &tag, &main, &[("fwd.h", fwd)], POLICY, LADDERS, None);
        for text in judged(&run) {
            assert!(!text.contains("friend int ::legacy::f() {"), "{tag}: {text}");
        }
    }
}

/// The limit of the rule with ladders (docs/wp/WP-579.md). `other` moves
/// without ladders. With them the one error of the first image stands at no
/// edit, so it leads to no entity, and the run withdraws every move.
fn moves_only_without_ladders(name: &str, declaration: &str, source: &str, value: &str) {
    let fwd = format!("namespace legacy {{\n#define BOTH {declaration} void keep();\nBOTH\n}}\n");
    let main = format!(
        "#include \"fwd.h\"\nnamespace legacy {{ {source} }}\n{REST}\
         namespace legacy {{ int second() {{ return 0; }} }}\n\
         int main() {{ return legacy::other() + legacy::second() + {value}; }}\n"
    );
    for std in STANDARDS {
        for (mode, options) in [("ordinary", &[][..]), ("ladders", LADDERS)] {
            let tag = format!("wp579-moves-{name}-{mode}-{std}");
            let run = migrate_at(std, &tag, &main, &[("fwd.h", &fwd)], POLICY, options, None);
            let moved = run.patch.contains("+namespace acme { int other()");
            assert_eq!(moved, mode == "ordinary", "{tag}: {:?}: {:?}", run.stop(), run.patch);
            if mode == "ladders" {
                assert_eq!((run.stop(), run.patch.as_str()), ("base_verified", ""), "{tag}");
            }
        }
    }
}

#[test]
fn wp579_moves_beside_a_friend_class() {
    let source = "class K { friend struct S; int p = 5; }; struct S { int a() { return K().p; } };";
    moves_only_without_ladders("friend-class", "struct S;", source, "legacy::S().a()");
}

#[test]
fn wp579_moves_beside_a_friend_function() {
    let source = "class K { friend int f(); int p = 5; }; int f() { return K().p; }";
    moves_only_without_ladders("friend-function", "int f();", source, "legacy::f()");
}

#[test]
fn wp579_moves_beside_a_friend_class_template() {
    let source = "class K { template<class T> friend struct V; int p = 5; }; \
                  template<class T> struct V { int a = K().p; };";
    moves_only_without_ladders(
        "friend-template",
        "template<class T> struct V;",
        source,
        "legacy::V<int>().a",
    );
}

#[test]
fn wp579_moves_beside_a_function_template_instantiation() {
    let declaration = "template<class T> int f(T) { return 1; }";
    moves_only_without_ladders(
        "instantiation",
        declaration,
        "template int f<int>(int);",
        "legacy::f(1)",
    );
}

#[test]
fn wp579_moves_beside_a_function_template_specialization() {
    let declaration = "template<class T> int f(T) { return 1; } template<> int f<int>(int);";
    let source = "template<> int f<int>(int) { return 4; }";
    moves_only_without_ladders("specialization", declaration, source, "legacy::f(1)");
}

/// Without ladders. `T` is forward-declared in the opening which also holds
/// the macro body with `keep`. That opening is refused at first and split in
/// the next round. The refused head waits for that and pins nothing.
fn neighbour_moves(name: &str, declaration: &str, definition: &str, value: &str, moved: &str) {
    let fwd = format!(
        "namespace legacy {{\n#define BOTH class Str; void keep();\nBOTH\n{declaration}\n}}\n"
    );
    let main = format!(
        "#include \"fwd.h\"\nnamespace legacy {{ class Str {{ }}; {definition} \
         int uu() {{ return {value}; }} }}\n{REST}\
         int main() {{ return legacy::other() + legacy::uu(); }}\n"
    );
    for std in STANDARDS {
        let tag = format!("wp579-neighbour-{name}-{std}");
        let run = migrate_at(std, &tag, &main, &[("fwd.h", &fwd)], POLICY, &[], None);
        assert!(run.patch.contains(moved), "{tag}: `{moved}` is not in\n{}", run.patch);
        assert_eq!(get_u64(&run.summary, "pins_added"), Some(1), "{tag}");
    }
}

#[test]
fn wp579_neighbour_class_moves_without_ladders() {
    let class = "class T { public: int a = 3; };";
    neighbour_moves("class", "class T;", class, "T().a", "namespace acme { class T {");
}

#[test]
fn wp579_neighbour_class_template_moves_without_ladders() {
    let class = "template<class X> class T { public: int a = 3; };";
    let moved = "namespace acme { template<class X> class T {";
    neighbour_moves("template", "template<class X> class T;", class, "T<int>().a", moved);
}

#[test]
fn wp579_neighbour_enum_moves_without_ladders() {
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
fn wp579_neighbour_specialization_moves_without_ladders() {
    let class = "template<> struct V<int> { int a = 3; };";
    let moved = "namespace acme { template<> struct V<int> {";
    let declaration = "template<class X> struct V { int a = 1; };";
    neighbour_moves("specialization", declaration, class, "V<int>().a", moved);
}
