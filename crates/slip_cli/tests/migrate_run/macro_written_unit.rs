//! WP-996: a macro of a read-only header writes a template in a namespace that moves
//! (`spec/landed/migrate/WP-996.md`). The parameters of the template have the namespace
//! as their parent, and the text of the macro spells their names. They were told to the
//! front end as entities that stay, and one in an unnamed namespace left the reader
//! without an outcome digest (`StayInUnnamedNamespace`).
use super::unplanned_reader::{apply, value_of};
use super::wp463_ladders::rows;
use super::*;

const STANDARD: &str = "gnu++23";
const TEMPLATE: &str = "#define DEFINE(N) template <class T> int N(T x) { return x; }\n";
const FUNCTION: &str = "#define DEFINE(N) int N(int x) { return x; }\n";

/// `body` in an unnamed namespace of `legacy`. The program returns 0 if `value` is 3.
fn program(body: &str, value: &str) -> String {
    format!(
        "#include \"dep/m.h\"\n\
         namespace legacy {{ namespace {{ {body} }} int run() {{ return {value}; }} }}\n\
         int main() {{ return legacy::run() - 3; }}\n"
    )
}

struct Ran {
    root: case_scratch::Scratch,
    code: i32,
    said: String,
    summary: Value,
    patch: String,
    sources: Vec<String>,
}

/// Migrates the files `src/…`, which are owned. `dep/m.h` is beside `src`, and no option
/// names it: it is read-only.
fn run(name: &str, digest: &str, policy: &str, files: &[(&str, &str)]) -> Ran {
    let root = test_root(&format!("macro-written-{name}-{digest}"));
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(root.join("dep")).unwrap();
    for (path, text) in files {
        fs::write(root.join(path), text).unwrap();
    }
    let sources = files.iter().filter_map(|(path, _)| path.strip_prefix("src/"));
    let sources: Vec<_> = sources
        .filter(|path| Path::new(path).extension().is_some_and(|ext| ext == "cpp"))
        .collect();
    let db = write_cdb_standard(&src, oracle::oracle().as_command_word(), &sources, STANDARD);
    let include = |dir: &Path| format!("\"-I{}\"", dir.display());
    let commands = fs::read_to_string(&db).unwrap().replace(&include(&src), &include(&root));
    fs::write(&db, commands).unwrap();
    fs::write(root.join("policy"), policy).unwrap();
    let mut args = os(&["migrate", "run", "-j", "1", "--from", "legacy", "--to", "acme"]);
    args.extend(os(&["--closed-world", "--placement-assumptions", "--judged-control"]));
    args.extend(os(&["--outcome-digest", digest, "--unlisted-readonly"]));
    for (flag, path) in [
        ("--owned", "src"),
        ("--unobserved", "src"),
        ("--relative-to", "src"),
        ("--db", "src/compile_commands.json"),
        ("--policy", "policy"),
        ("--store", "store"),
        ("--summary", "summary.json"),
        ("--patch", "final.patch"),
        ("--vfs", "vfs.json"),
        ("--rounds-dir", "rounds"),
    ] {
        args.extend([flag.into(), root.join(path).into()]);
    }
    let (code, out, err) = run_slip_switched(&args, Some("1"), None);
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let sources = sources.into_iter().map(str::to_owned).collect();
    Ran { root, code, said: format!("{out}\n{err}"), summary, patch, sources }
}

/// One source, with the digest as the only judge.
fn run_one(name: &str, header: &str, source: &str) -> Ran {
    run(name, "only", "", &[("dep/m.h", header), ("src/a.cpp", source)])
}

impl Ran {
    fn value(&self) -> i32 {
        let sources: Vec<_> = self.sources.iter().map(String::as_str).collect();
        // The header is outside `src`, where the programs are built.
        fs::create_dir_all(self.root.join("src/dep")).unwrap();
        fs::copy(self.root.join("dep/m.h"), self.root.join("src/dep/m.h")).unwrap();
        value_of(&self.root, "src", &sources, STANDARD)
    }

    /// The records accept every reader and its digest is equal. The image is published,
    /// it has no file that the run does not own, and it returns what the source returns.
    fn is_published(&self) {
        let stop = get_str(&self.summary, "stop_reason");
        assert_eq!((self.code, stop), (0, Some("refusal_free")), "{}", self.said);
        let readers = Some(self.sources.len() as u64);
        for by in ["decided_by_records", "decided_by_digest"] {
            assert_eq!(get_u64(&self.summary, by), readers, "{by}: {}", self.said);
        }
        assert_eq!(get_u64(&self.summary, "decided_by_digest_over_records"), Some(0));
        let table = get_field(&self.summary, "digest_table").unwrap();
        let accepted = get_field(table, "accepted").unwrap();
        assert_eq!(get_u64(accepted, "equal"), readers, "{}", self.said);
        assert!(self.patch.contains("+namespace acme {"), "{}", self.patch);
        assert!(!self.patch.contains("m.h\n@@"), "{}", self.patch);
        assert_eq!(self.value(), 0, "before: {}", self.said);
        apply(&self.root);
        assert_eq!(self.value(), 0, "after: {}", self.patch);
    }

    /// Nothing is published. The result is the only item of the list.
    fn item(&self) -> Value {
        assert_eq!((self.code, &*self.patch), (1, ""), "{}", self.said);
        let list = fs::read(self.root.join("rounds/conflicts.json")).unwrap();
        let list = json::parse(&list).unwrap();
        let [item] = rows(&list, "items") else { panic!("{list:?}") };
        item.clone()
    }

    fn unknown(&self) -> Vec<&str> {
        let reasons = rows(&self.summary, "digest_unknown_reasons").iter();
        reasons.map(|of| get_str(of, "reason").unwrap()).collect()
    }
}

/// The class, the kind and the message of an item.
fn words(item: &Value) -> [&str; 3] {
    ["class", "kind", "message"].map(|key| get_str(item, key).unwrap())
}

fn published(name: &str, header: &str, body: &str, value: &str) {
    run_one(name, header, &program(body, value)).is_published();
}

#[test]
fn a_function_template_that_a_macro_writes_moves() {
    published("template", TEMPLATE, "DEFINE(identity)", "identity(3)");
}

/// The patch is the one of the time before WP-996.
#[test]
fn a_function_that_a_macro_writes_moves_as_before() {
    let ran = run_one("function", FUNCTION, &program("DEFINE(identity)", "identity(3)"));
    let expected = "--- a.cpp
+++ a.cpp
@@ -1,3 +1,3 @@
 #include \"dep/m.h\"
-namespace legacy { namespace { DEFINE(identity) } int run() { return identity(3); } }
-int main() { return legacy::run() - 3; }
+namespace acme { namespace { DEFINE(identity) } int run() { return identity(3); } }
+int main() { return acme::run() - 3; }
";
    assert_eq!(ran.patch, expected);
    ran.is_published();
}

/// V1. Two sources use the template through an owned header.
#[test]
fn a_template_of_a_macro_in_a_named_namespace_moves() {
    let header = "#pragma once\n#include \"dep/m.h\"\n\
                  namespace legacy { DEFINE(identity) int other(); }\n";
    let main = "#include \"s.h\"\n\
                int main() { return legacy::identity(1) + legacy::other() - 3; }\n";
    let other = "#include \"s.h\"\nnamespace legacy { int other() { return identity(2); } }\n";
    let files =
        [("dep/m.h", TEMPLATE), ("src/s.h", header), ("src/a.cpp", main), ("src/b.cpp", other)];
    run("named", "only", "", &files).is_published();
}

/// V2.
#[test]
fn a_class_template_that_a_macro_writes_moves() {
    let header = "#define BOX(N) template <class T> struct N { T v; };\n";
    published("class", header, "BOX(Box)", "Box<int>{3}.v");
}

/// V3.
#[test]
fn a_variable_template_that_a_macro_writes_moves() {
    let header = "#define VALUE(N) template <class T> T N = T(3);\n";
    published("variable", header, "VALUE(three)", "three<int>");
}

/// V4.
#[test]
fn a_template_of_a_macro_of_an_owned_header_moves() {
    let own = format!("#pragma once\n{TEMPLATE}");
    let main = program("DEFINE(identity)", "identity(3)").replace("dep/m.h", "own.h");
    let files = [("dep/m.h", "\n"), ("src/own.h", &own), ("src/a.cpp", &main)];
    run("owned", "only", "", &files).is_published();
}

/// V5. The template is not in the namespace that moves. The patch is the one of the time
/// before WP-996.
#[test]
fn a_template_of_a_macro_outside_the_namespace_stays() {
    let main = "#include \"dep/m.h\"
DEFINE(identity)
namespace legacy { int run() { return identity(3); } }
int main() { return legacy::run() - 3; }\n";
    let ran = run_one("outside", TEMPLATE, main);
    let expected = "--- a.cpp
+++ a.cpp
@@ -1,4 +1,4 @@
 #include \"dep/m.h\"
 DEFINE(identity)
-namespace legacy { int run() { return identity(3); } }
-int main() { return legacy::run() - 3; }
+namespace acme { int run() { return identity(3); } }
+int main() { return acme::run() - 3; }
";
    assert_eq!(ran.patch, expected);
    ran.is_published();
}

/// V6. The text of the macro names the namespace that moves, and no edit reaches it. The
/// template ends as the function does: the image does not parse, and the item has the
/// place in the header and the place of the expansion.
#[test]
fn a_macro_that_names_the_moving_namespace_is_a_spelling_item() {
    for (name, head) in
        [("names-function", "int N(int x)"), ("names-template", "template <class T> int N(T x)")]
    {
        let header = format!("#define DEFINE(N) {head} {{ return legacy::helper(x); }}\n");
        let source = "#include \"dep/m.h\"
namespace legacy {
inline int helper(int x) { return x; }
namespace { DEFINE(identity) }
int run() { return identity(3); }
}
int main() { return legacy::run() - 3; }\n";
        let ran = run_one(name, &header, source);
        let item = ran.item();
        let expected =
            ["spelling", "sema_undeclared_var_use", "use of undeclared identifier 'legacy'"];
        assert_eq!(words(&item), expected, "{name}");
        let at = |of: &Value| {
            let file = Path::new(get_str(of, "file").unwrap()).strip_prefix(&*ran.root).unwrap();
            (file.to_str().unwrap().to_owned(), get_u64(of, "line").unwrap())
        };
        assert_eq!(at(get_field(&item, "place").unwrap()), ("dep/m.h".into(), 1), "{name}");
        let [used] = rows(&item, "used_at") else { panic!("{item:?}") };
        assert_eq!(at(used), ("src/a.cpp".into(), 4), "{name}");
    }
}

/// The text of the macro has the name of the unit itself. That is an entity of the header
/// (`spec/verify.md` §2.1), and it stays: a template as a function.
#[test]
fn a_macro_that_spells_the_name_of_the_unit_writes_one_that_stays() {
    for (name, head) in [
        ("spells-function", "int identity(int x)"),
        ("spells-template", "template <class T> int identity(T x)"),
    ] {
        let header = format!("#define DEFINE() {head} {{ return x; }}\n");
        let ran = run_one(name, &header, &program("DEFINE()", "identity(3)"));
        let expected =
            ["spelling", "sema_undeclared_var_use", "use of undeclared identifier 'identity'"];
        assert_eq!(words(&ran.item()), expected, "{name}");
    }
}

/// V7.
#[test]
fn a_template_of_a_macro_that_calls_another_moves() {
    let header = "#define INNER(N) template <class T> int N(T x) { return x; }\n\
                  #define DEFINE(N) INNER(N)\n";
    published("nested", header, "DEFINE(identity)", "identity(3)");
}

/// V8. No file spells the name.
#[test]
fn a_template_with_a_pasted_name_moves() {
    let header = "#define DEFINE(N) template <class T> int N##_impl(T x) { return x; }\n";
    published("pasted", header, "DEFINE(identity)", "identity_impl(3)");
}

/// V9. A class template, a function template that makes it, and a member template that is
/// defined outside, with its body written after the macro. Reduced from real code.
#[test]
fn the_templates_of_a_matcher_macro_move() {
    let header = "#define MATCHER_P(name, p) \\
  template <class P> class name##Matcher { \\
  public: \\
    explicit name##Matcher(P v) : p(v) {} \\
    template <class A> bool match(const A& arg) const; \\
    P p; \\
  }; \\
  template <class P> name##Matcher<P> name(P v) { return name##Matcher<P>(v); } \\
  template <class P> template <class A> bool name##Matcher<P>::match(const A& arg) const\n";
    let body = "MATCHER_P(IsNear, p) { return arg == p; }";
    published("matcher", header, body, "IsNear(3).match(3) ? 3 : 4");
}

/// V10. A stay that is declared is one still, and the front end has no movement for one
/// in an unnamed namespace, as in `wp956_a_stay_in_an_unnamed_namespace_is_unknown`.
#[test]
fn a_declared_stay_of_a_template_that_a_macro_writes_is_unknown() {
    let main = "#include \"dep/m.h\"
namespace legacy {
namespace { DEFINE(identity) }
inline int g() { return 4; }
}
int main() { return legacy::identity(3) + legacy::g() - 7; }\n";
    let policy = "stay legacy::(anonymous namespace)::identity\n";
    let why = "source: the front end refuses the move of the plan: StayInUnnamedNamespace: \
               `legacy::(anonymous namespace)::identity`, at ";
    let files = [("dep/m.h", TEMPLATE), ("src/a.cpp", main)];
    let only = run("stay", "only", policy, &files);
    let item = only.item();
    let message = format!("the outcome digest is unknown: {why}a.cpp:3");
    assert_eq!(words(&item), ["proof", "digest_unknown", &message]);
    // The compiler has the last word.
    let first = run("stay", "first", policy, &files);
    let why = format!("{why}{}:3", first.root.join("src/a.cpp").display());
    assert_eq!((first.code, first.unknown()), (0, vec![&*why]), "{}", first.said);
    assert_eq!(get_u64(&first.summary, "decided_by_digest"), Some(0));
    assert!(first.patch.contains("+int main() { return legacy::identity(3) + acme::g()"));
    assert_eq!(first.value(), 0);
    apply(&first.root);
    assert_eq!(first.value(), 0, "{}", first.patch);
}

/// V11.
#[test]
fn a_specialization_written_by_hand_moves_with_its_template() {
    let body = "DEFINE(identity)\ntemplate <> int identity(char x) { return x + 1; }\n";
    published("specialized", TEMPLATE, body, "identity(1) + identity('\\1')");
}

/// The other units with parameters that have the namespace as their parent. A declarator
/// has some without any template.
#[test]
fn every_unit_with_parameters_that_a_macro_writes_moves() {
    for (name, macro_text, body, value) in [
        ("alias", "template <class T> using N = T;", "DEFINE(Same)", "Same<int>(3)"),
        (
            "concept",
            "template <class T> concept N = sizeof(T) > 1;",
            "DEFINE(Big)",
            "Big<int> ? 3 : 4",
        ),
        (
            "partial",
            "template <class T> struct N { static const int v = 1; }; \
             template <class T> struct N<T *> { static const int v = 2; };",
            "DEFINE(Box)",
            "Box<int>::v + Box<int *>::v",
        ),
        (
            "variable-partial",
            "template <class T> int N = 1; template <> int N<char> = 2; \
             template <class T> int N<T *> = 0;",
            "DEFINE(val)",
            "val<int> + val<char> + val<int *>",
        ),
        (
            "guide",
            "template <class T> struct N { T v; N(T x, int) : v(x) {} }; \
             template <class T> N(T, int) -> N<T>;",
            "DEFINE(Box)",
            "Box(3, 0).v",
        ),
        (
            "member",
            "template <class T> struct N { int f(T x) const; }; \
             template <class T> int N<T>::f(T x) const { return x; }",
            "DEFINE(Box)",
            "Box<int>{}.f(3)",
        ),
        ("value", "template <int V> int N() { return V; }", "DEFINE(number)", "number<3>()"),
        (
            "template-template",
            "template <template <class> class C> int N(C<int> x) { return x.v; }",
            "template <class T> struct Box { T v; }; DEFINE(get)",
            "get(Box<int>{3})",
        ),
        ("pointer", "int (*N)(int x) = nullptr;", "DEFINE(pointer)", "pointer ? 4 : 3"),
        ("function-type", "typedef int N(int x);", "DEFINE(Type)", "sizeof(Type *) ? 3 : 4"),
    ] {
        published(name, &format!("#define DEFINE(N) {macro_text}\n"), body, value);
    }
}
