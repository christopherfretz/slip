//! Probes for WP-787. Each program returns 3 with Clang and with GCC.
use super::refused_openings::{ENGINE, Files, Ran, STANDARDS, run};
use super::wp463_ladders::rows;
use super::wp630_known_base::both_gcc;
use super::wp636_stays::{control, moved};
use super::*;

fn stayed(ran: &Ran) -> Vec<String> {
    let stays = rows(control(&ran.summary), "stays").iter();
    let units = stays.flat_map(|stay| rows(stay, "units"));
    let mut names: Vec<_> =
        units.map(|unit| get_str(unit, "name").unwrap().replace("legacy::", "")).collect();
    names.sort_unstable();
    names
}

/// The engine publishes, `kept` is all that stays after a judgment, and `moves`
/// units move.
fn ends(tag: &str, files: &Files, kept: &[&str], moves: u64) {
    let gcc = both_gcc();
    for standard in STANDARDS {
        let ran = run(&format!("zz-{tag}"), files, standard, ENGINE, &gcc);
        let end = (ran.stop().to_owned(), stayed(&ran), moved(&ran.summary));
        let kept: Vec<_> = kept.iter().map(|&name| name.to_owned()).collect();
        assert_eq!(end, ("refusal_free".to_owned(), kept, moves), "{tag} {standard}");
    }
}

/// Read-only: it finds `show` through the argument, and has a fallback.
const PRINT: &str = "#pragma once
namespace legacy { template <class T> struct Held; }
namespace gt {
template <class T> int show(const T &) { return 0; }
template <class T> int print(const T &t) { return show(t); }
}
#define PARSE(n) parse(n)
";
const PRINT_H: &str = "../dep/print.h";
const REST: &str = "struct Other { int o; };\ninline int unrelated() { return 1; }\n";

fn program(body: &str, main: &str) -> Files {
    let include = "#pragma once\n#include \"dep.h\"\n#include \"print.h\"\n";
    vec![
        (PRINT_H, PRINT.into()),
        ("a.h", format!("{include}namespace legacy {{\n{body}{REST}}}\n")),
        ("m.cpp", format!("#include \"a.h\"\nint main() {{ return {main}; }}\n")),
    ]
}

/// Program (a) of the package: the class stays, `show` is found through it.
#[test]
fn zz_wp787_a_function_found_through_a_class_that_stays_stays_with_it() {
    let body = "class Fn { public: int n = 2; };\ninline int show(const Fn &f) { return f.n; }\n";
    let files = program(body, "gt::print(legacy::Fn()) + legacy::unrelated()");
    ends("a", &files, &["show(const Fn &)"], 2);
}

/// The class-template form of (a).
#[test]
fn zz_wp787_a_function_found_through_a_class_template_that_stays_stays_with_it() {
    let body = "template <class T> struct Held { T n; };
template <class T> int show(const Held<T> &f) { return f.n; }\n";
    let files = program(body, "gt::print(legacy::Held<int>{2}) + legacy::unrelated()");
    ends("a-template", &files, &["show"], 2);
}

/// Program (b): a use that no edit writes, in a class that stays.
#[test]
fn zz_wp787_what_an_unedited_use_in_a_class_that_stays_finds_stays() {
    let body = "inline int parse(int n) { return n; }
class Fn { public: int n = 2; int get() const { return PARSE(n); } };\n";
    let files = program(body, "legacy::Fn().get() + legacy::unrelated()");
    ends("b", &files, &["parse(int)"], 2);
}

/// (b), and the first error names another unit: `helper` instantiates it.
#[test]
fn zz_wp787_what_an_unedited_use_finds_stays_and_not_the_unit_that_the_error_names() {
    let body = "inline int parse(int n) { return n; }
class Fn { public: int n = 2; template <class T> int get(T t) const { return parse(t); } };
inline int helper() { return Fn().get(2); }\n";
    let files = program(body, "legacy::helper() + legacy::unrelated()");
    ends("b-other", &files, &["parse(int)"], 3);
}

/// Only `low(int)` is lost. With `low(Wide)` kept back too, `Wide` moves away
/// from it, the call in `gt` falls back, and nothing is published.
#[test]
fn zz_wp787_a_function_that_no_lost_use_finds_does_not_stay() {
    let body = "struct Wide { int w; };
inline int show(int n) { return n; }
inline int show(Wide x) { return x.w; }
#define SHOW(n) (show(n) + 0)
class Fn { public: int n = 2;
  static int one(int n) { return SHOW(n); }
  static int two(Wide x) { return SHOW(x); } };\n";
    let main = "legacy::Fn::one(1) + legacy::Fn::two(legacy::Wide{1}) \
                + gt::print(legacy::Wide{1}) - 1 + legacy::unrelated()";
    ends("wide", &program(body, main), &["show(int)"], 4);
}

/// The same over-hold costs what was published before: the file that cannot be
/// written has its class in a source, and `main` is in another one. Before this
/// change `first` and `second` move here.
#[test]
fn zz_wp787_what_another_source_published_is_not_lost() {
    let body = "struct Wide { int w; };
inline int show(int n) { return n; }
inline int show(Wide x) { return x.w; }
#define SHOW(n) (show(n) + 0)\n";
    let main = "k() + legacy::first() + legacy::second() + gt::print(legacy::Wide{1})";
    let mut files = program(body, main);
    let decls =
        "int k();\nnamespace legacy { int first() { return 1; } int second() { return 0; } }\n";
    files[2].1 = files[2].1.replace("int main", &format!("{decls}int main"));
    let class = "class Fn {\npublic:\n  static int one() { return SHOW(1); }\n  \
                 static int two() { return SHOW(Wide{2}); }\n};";
    let k = "int k() { return legacy::Fn::one(); }";
    files.push(("k.cpp", format!("#include \"a.h\"\nnamespace legacy {{\n{class}\n}}\n{k}\n")));
    ends("lost", &files, &["show(int)"], 6);
}
