use super::conflict_list::{at, items, readers, strings, what};
use super::conflict_resolutions::file;
use super::wp438_judge::run_to_end;
use super::wp636_stays::same_value;
use super::*;

const OLD: (&str, &str) =
    ("dep/old.h", "namespace legacy { struct Dep {}; }\nusing namespace legacy;\n");
const TYPES: (&str, &str) = (
    "types.h",
    "#pragma once\nnamespace legacy { struct Base {}; struct Alpha : Base {}; struct Mid : Base {}; }\n",
);
const ONE: (&str, &str) = ("nodes.def", "NODE(Mid)\n#undef NODE\n");
const COUNT1: &str = "#include \"dep/old.h\"
#include \"types.h\"
int total = 0
#define NODE(T) + (int)sizeof(T)
#include \"nodes.def\"
;
int main() { return total; }\n";

fn go(tag: &str, main: &str, files: &[(&str, &str)], value: i32) {
    let root = test_root(&format!("zz-{tag}"));
    let rounds = root.join("rounds");
    let rounds = ["--rounds-dir", rounds.to_str().unwrap()];
    let options = [&["--judged-control", "--outcome-digest", "only"][..], &rounds].concat();
    let (code, said, summary) =
        run_to_end(&root, "3", main, "", files, (&options, "c++23"), |_| {});
    println!("PROBE {tag}: code={code} stop={:?}", get_str(&summary, "stop_reason"));
    if let Ok(p) = fs::read_to_string(root.join("final.patch")) {
        for l in p.lines().filter(|l| (l.starts_with('+') || l.starts_with('-') || l.starts_with("diff"))) {
            println!("PROBE {tag}: patch {l}");
        }
    }
    if get_str(&summary, "stop_reason") == Some("conflicts") {
        let list = json::parse(file(&root, "conflicts.json").as_bytes()).unwrap();
        let count = get_field(&list, "readers").unwrap();
        let count = ["accepted", "not_parsed", "refused"].map(|key| get_u64(count, key).unwrap());
        println!("PROBE {tag}: readers {count:?}");
        for item in items(&list) {
            let names = strings(readers(item), "first");
            let names: Vec<_> = names.iter().map(|n| n.rsplit('/').next().unwrap()).collect();
            println!(
                "PROBE {tag}: item {:?} after={:?} at={:?} {names:?} {:?}",
                what(item),
                get_str(item, "after").is_some(),
                at(item),
                get_str(item, "message")
            );
        }
    } else if code != 0 {
        println!("PROBE {tag}: said {said}");
    }
    same_value("c++23", &root, &summary, value);
    println!("PROBE {tag}: values equal");
}

fn fun(body: &str) -> String {
    format!("#include \"types.h\"\n{}\n", body.replace("LIST", "\n#include \"nodes.def\"\n"))
}

macro_rules! t {
    ($name:ident, $other:expr) => {
        #[test]
        fn $name() {
            let other: String = $other;
            go(stringify!($name), COUNT1, &[OLD, TYPES, ONE, ("other.cpp", &other)], 1);
        }
    };
}

// injected-class-name: the reader could take the path
t!(zz_injected, fun("struct Host : legacy::Mid { static int f() { return 0
#define NODE(T) + (int)sizeof(T)LIST; } };
int other() { return Host::f(); }"));
t!(zz_injected_template, fun("template<class> struct Host : legacy::Mid { static int f() { return 0
#define NODE(T) + (int)sizeof(T)LIST; } };
int other() { return Host<int>::f(); }"));
// a base-specifier and a template argument
t!(zz_base_spec, fun("#define NODE(T) struct Host##_ : legacy::Base { legacy::T *p; };LIST"));
t!(zz_template_arg, fun("namespace legacy { template<class X> struct W { X x; }; int other() { return 0
#define NODE(T) + (int)sizeof(W<T>)LIST; } }"));
// paste behind an empty left operand: a path is fine there
t!(zz_paste_empty, fun("namespace legacy {
#define CAT(a, b) a##b
#define NODE(T) int other() { return (int)sizeof(CAT(, T)); }LIST}"));
t!(zz_paste_va_comma, fun("namespace legacy {
template<class...X> int cnt() { return (0 + ... + (int)sizeof(X)); }
#define CNT(a, ...) cnt<a, ##__VA_ARGS__>()
#define NODE(T) int other() { return CNT(Base, T); }LIST}"));
// stringizing holder
t!(zz_stringize, fun("#define NODE(T) const char *s = #T;LIST"));
t!(zz_stringize_use, fun("namespace legacy { int other() { const char *s = \"\"
#define NODE(T) #T
;
#undef NODE
#define NODE(T) return (int)sizeof(T) + (int)sizeof(#T);LIST} }"));
// nested macro call holders
t!(zz_nested_decl, fun("#include <cstddef>
namespace legacy {
#define DECL(T) struct T;
#define NODE(T) DECL(T)LIST}"));
t!(zz_nested_local, fun("int other() {
#define DECL(T) int T = 0; (void)T;
#define NODE(T) DECL(T)LIST return 0; }"));
t!(zz_pasted_nodecl, fun("#define NODE(T) int k##T = 1; int tag##T;LIST"));
// the list twice in one reader: declares and uses
t!(zz_twice, fun("namespace legacy {
#define NODE(T) struct T;LIST
#define NODE(T) int other() { return (int)sizeof(T); }LIST}"));
t!(zz_twice_global, fun("#include \"dep/old.h\"
namespace legacy {
#define NODE(T) struct T;LIST}
int other() { return 0
#define NODE(T) + (int)sizeof(T)LIST; }"));
// scoped enumerators through `using enum`
#[test]
fn zz_using_enum() {
    let types = "#pragma once\nnamespace legacy { enum class Color { Red = 2 }; }\n";
    let main = "#include \"dep/old.h\"
#include \"types.h\"
int total = 0
#define NODE(T) + (int)Color::T
#include \"nodes.def\"
;
int main() { return total; }\n";
    let other = fun("int other() { using enum legacy::Color; return 0
#define NODE(T) + (int)T LIST; }");
    let nodes = ("nodes.def", "NODE(Red)\n#undef NODE\n");
    go("using_enum", main, &[OLD, ("types.h", types), nodes, ("other.cpp", &other)], 2);
}
// a list in an OUTER call that one reader empties
#[test]
fn zz_outer_empty() {
    let nodes = ("nodes.def", "OUTER(NODE(Mid))\n#undef NODE\n#undef OUTER\n");
    let main = "#include \"dep/old.h\"
#include \"types.h\"
int total = 0
#define OUTER(x) x
#define NODE(T) + (int)sizeof(T)
#include \"nodes.def\"
;
int main() { return total; }\n";
    let drop = fun("#define OUTER(x)\n#define NODE(T) struct T;LIST");
    let keep = fun("namespace legacy {\n#define OUTER(x) x\n#define NODE(T) struct T;LIST}");
    go("outer_empty", main, &[OLD, TYPES, nodes, ("other.cpp", &drop)], 1);
    go("outer_kept", main, &[OLD, TYPES, nodes, ("other.cpp", &keep)], 1);
}
// a friend declaration: `friend struct ::acme::Mid;` is valid
t!(zz_friend, fun("namespace legacy { struct Host {
#define NODE(T) friend struct T;LIST}; }"));
// an elaborated type specifier that only refers: a path is valid
t!(zz_elaborated_ref, fun("namespace legacy { int other() { return 0
#define NODE(T) + (int)sizeof(struct T)LIST; } }"));
t!(zz_elaborated_ptr, fun("namespace legacy {
#define NODE(T) struct T *p##_ = nullptr;LIST}"));
// an alias by typedef: the path names the same type
t!(zz_typedef, fun("int other() { typedef legacy::Mid Mid; return 0
#define NODE(T) + (int)sizeof(T)LIST; }"));
// a base specifier and a use: the reader could take the path
t!(zz_base_spec2, fun("namespace legacy {
#define NODE(T) struct Host##_ : T { T *p; };LIST}"));
// a stringized name that the program reads
#[test]
fn zz_stringize_read() {
    let main = "#include \"dep/old.h\"
#include \"types.h\"
extern const char *s;
int total = 0
#define NODE(T) + (int)sizeof(T)
#include \"nodes.def\"
;
int main() { return total + (s[0] == 'M'); }\n";
    let other = fun("#define NODE(T) const char *s = #T;LIST");
    go("stringize_read", main, &[OLD, TYPES, ONE, ("other.cpp", &other)], 2);
}
#[test]
fn zz_alias_template() {
    let types = "#pragma once\nnamespace legacy { template<class> struct Box { int a; }; }\n";
    let main = "#include \"dep/old.h\"
#include \"types.h\"
int total = 0
#define NODE(T) + (int)sizeof(T<int>)
#include \"nodes.def\"
;
int main() { return total; }\n";
    let other = fun("struct Host { template<class X> using Box = legacy::Box<X>; int f() { return 0
#define NODE(T) + (int)sizeof(T<int>)LIST; } };");
    let nodes = ("nodes.def", "NODE(Box)\n#undef NODE\n");
    go("alias_template", main, &[OLD, ("types.h", types), nodes, ("other.cpp", &other)], 4);
}
#[test]
fn zz_namespace_alias() {
    let types = "#pragma once\nnamespace legacy { namespace fs { struct S { int a; }; } }\n";
    let main = "#include \"dep/old.h\"
#include \"types.h\"
int total = 0
#define NODE(T) + (int)sizeof(T::S)
#include \"nodes.def\"
;
int main() { return total; }\n";
    let other = fun("int other() { namespace fs = legacy::fs; return 0
#define NODE(T) + (int)sizeof(T::S)LIST; }");
    let nodes = ("nodes.def", "NODE(fs)\n#undef NODE\n");
    go("namespace_alias", main, &[OLD, ("types.h", types), nodes, ("other.cpp", &other)], 4);
}
