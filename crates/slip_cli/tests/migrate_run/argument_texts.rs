//! WP-727. A macro argument is written once and read in several places. Where
//! the readings want different texts, the engine and the site ladders try the
//! one text that starts at the root, and the comparison of the image decides.
//! `Value` stays, since a read-only file declares it, and `User : Value` moves.
//! In a member of `User` the name needs no path, and outside it needs one.
use super::wp463_ladders::{report, rows};
use super::wp571_split::{LADDERS, Run, migrate_at};
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
const ENGINE: &[&str] = &["--judged-control"];
const ORDINARY: &[&str] = &[];

const DEP: &str = "#pragma once\nnamespace legacy {\nclass Value;\n}\n";
/// The argument `V` at namespace scope and in the body of a member of `C`.
const GET: &str = "#define GET(C, V) V *C::get() { V *p = this; return p; }";

pub(super) type Files = Vec<(&'static str, String)>;

/// `GET(User, Value)` with `more` after the member that it defines. Each
/// program returns 7 if `test` holds.
fn program(more: &str, test: &str) -> Files {
    let a = format!(
        "#pragma once\n#include \"dep/dep.h\"\n{GET} {more}
namespace legacy {{
class Value {{
public:
  int v = 3;
  int pad[2] = {{}};
  int m() {{ return 5; }}
  static Value *self(Value *q) {{ return q; }}
}};
}}
"
    );
    let u = "#pragma once\n#include \"a.h\"
namespace legacy {
class User : public Value {
public:
  Value *get();
};
inline GET(User, Value)
}
";
    let main = format!(
        "#include \"u.h\"
int main() {{ legacy::User u; return u.get()->v == 3 && ({test}) ? 7 : 9; }}\n"
    );
    vec![("dep/dep.h", DEP.into()), ("a.h", a), ("u.h", u.into()), ("m.cpp", main)]
}

/// `files` with `from` of the file `name` written as `to`.
fn with(mut files: Files, name: &str, from: &str, to: &str) -> Files {
    let (_, text) = files.iter_mut().find(|f| f.0 == name).unwrap();
    assert!(text.contains(from), "{name}: {from}");
    *text = text.replace(from, to);
    files
}

/// Migrates `files`. The sources and the image return 7 with Clang and with
/// each GCC of the host.
fn migrate(standard: &str, tag: &str, files: &Files, options: &[&str]) -> Run {
    let tag = format!("argument-texts-{tag}-{standard}{}", options.concat());
    let (main, rest): (Vec<_>, Vec<_>) = files.iter().partition(|f| f.0 == "m.cpp");
    let rest: Vec<_> = rest.iter().map(|(name, text)| (*name, &**text)).collect();
    let run = migrate_at(standard, &tag, &main[0].1, &rest, "", options, None);
    assert_eq!(run.code, 7, "{tag}: {}", run.patch);
    assert_eq!(by_gcc(&run.root, standard, files), 7, "{tag}: sources");
    if !run.patch.is_empty() {
        assert_eq!(by_gcc(&run.root, standard, &image(&run, files)), 7, "{tag}: {}", run.patch);
    }
    run
}

/// `files` as published.
pub(super) fn image(run: &Run, files: &Files) -> Files {
    let src = run.root.join("src");
    let vfs = json::parse(&fs::read(run.root.join("vfs.json")).unwrap()).unwrap();
    let mut written = BTreeMap::new();
    for dir in rows(&vfs, "roots") {
        let at = Path::new(get_str(dir, "name").unwrap());
        for file in rows(dir, "contents") {
            let text = fs::read_to_string(get_str(file, "external-contents").unwrap()).unwrap();
            written.insert(at.join(get_str(file, "name").unwrap()), text);
        }
    }
    let image = files.iter().map(|(name, text)| {
        (*name, written.remove(&src.join(name)).unwrap_or_else(|| text.clone()))
    });
    let image = image.collect();
    assert!(written.is_empty(), "{written:?}");
    image
}

/// What the program of `files` returns, built by `compiler`.
pub(super) fn returns(mut compiler: Command, root: &Path, standard: &str, files: &Files) -> i32 {
    let (dir, program) = (root.join("built"), root.join("built-program"));
    fs::create_dir_all(dir.join("dep")).unwrap();
    for (name, text) in files {
        fs::write(dir.join(name), text).unwrap();
    }
    compiler.arg(format!("-std={standard}")).arg("-w").arg("-I").arg(&dir);
    compiler.args(files.iter().filter(|f| f.0.ends_with("cpp")).map(|f| dir.join(f.0)));
    let out = compiler.arg("-o").arg(&program).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    proc::program(&program).status().unwrap().code().unwrap()
}

/// With GCC 13, where the host has it, and with `g++`. Both must agree.
pub(super) fn by_gcc(root: &Path, standard: &str, files: &Files) -> i32 {
    let thirteen = oracle::find_subject(&["g++-13"]).map(|gcc| {
        let mut gcc = gcc.command();
        gcc.env("PATH", std::env::var_os("PATH").unwrap());
        gcc
    });
    let gccs = thirteen.into_iter().chain([proc::program("g++")]);
    let codes: BTreeSet<_> = gccs.map(|gcc| returns(gcc, root, standard, files)).collect();
    assert_eq!(codes.len(), 1, "{codes:?}");
    codes.into_iter().next().unwrap()
}

/// The classes of each site that has the class `class`, in the first map.
fn sites<'a>(run: &'a Run, class: &str) -> Vec<(Vec<&'a str>, u64)> {
    rows(report(&run.summary), "sites")
        .iter()
        .map(|site| {
            let classes = rows(site, "classes").iter().filter_map(Value::as_str).collect();
            (classes, get_u64(site, "candidates").unwrap())
        })
        .filter(|(classes, _): &(Vec<_>, _)| classes.contains(&class))
        .collect()
}

/// How many arguments were offered their rooted text, and how many got it.
fn rooted(run: &Run) -> (u64, u64) {
    let counts = report(&run.summary).get("rooted_arguments").unwrap();
    (get_u64(counts, "offered").unwrap(), get_u64(counts, "written").unwrap())
}

fn assert_writes(run: &Run, tag: &str, lines: &[&str]) {
    assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
    for line in lines {
        let written = run.patch.lines().any(|l| l.strip_prefix('+') == Some(line));
        assert!(written, "{tag}: {line}\n{}", run.patch);
    }
}

/// Neither mode publishes anything, at any standard, and `offered` arguments
/// got an offer in each. The runs are those with `--judged-control`.
fn assert_refused(tag: &str, files: &Files, offered: u64) -> Vec<Run> {
    let mut engine = Vec::new();
    for standard in STANDARDS {
        for (options, stop) in [(ENGINE, "rejected"), (LADDERS, "base_verified")] {
            let run = migrate(standard, tag, files, options);
            assert_eq!((run.stop(), &*run.patch), (stop, ""), "{tag}: {:?}", run.summary);
            assert_eq!(rooted(&run), (offered, 0), "{tag} {standard} {options:?}");
            let named = sites(&run, "rooted_argument");
            assert_eq!(named.len() as u64, offered, "{tag} {standard} {options:?}: {named:?}");
            if options == ENGINE {
                engine.push(run);
            }
        }
    }
    engine
}

/// The report names the site and counts it. The ordinary run never tries the
/// offer, since its judge takes no site whose uses disagree, and holds the move
/// as before.
#[test]
fn an_argument_read_in_two_scopes_gets_the_rooted_text() {
    let files = program("", "true");
    for standard in STANDARDS {
        for options in [ENGINE, LADDERS] {
            let run = migrate(standard, "reduced", &files, options);
            let lines =
                ["class User : public ::legacy::Value {", "inline GET(User, ::legacy::Value)"];
            assert_writes(&run, standard, &lines);
            assert_eq!(rooted(&run), (1, 1));
            assert_eq!(
                sites(&run, "rooted_argument"),
                [(vec!["uses_disagree", "rooted_argument"], 1)]
            );
        }
        let run = migrate(standard, "reduced", &files, ORDINARY);
        assert_eq!((run.stop(), &*run.patch), ("refusal_free", ""), "{:?}", run.summary);
        let reasons = get_field(&rows(&run.summary, "rounds")[0], "sites_by_reason").unwrap();
        assert_eq!(get_u64(reasons, "uses_disagree"), Some(1), "{reasons:?}");
    }
}

/// Many readings of one argument, the argument passed on by other macros, as
/// part of a longer one, and a macro used in two files in other namespaces.
#[test]
fn each_place_that_takes_a_type_takes_the_rooted_text() {
    let more = "\\
inline V *in_function(User &u) { V *q = &u; class V *e = q; return e; } \\
inline int in_member_name(User &u) { User *q = &u; int V::*d = &V::v; return q->V::m() + u.*d; } \\
struct Holds { V x; V *in_class() { return true ? &x :V::self(&x); } operator V &() { return x; } }; \\
template <class T> struct Trait { static constexpr int id = 1; }; \\
template <> struct Trait<V> { static constexpr int id = 2; }; \\
template <class T> int in_template(T *t) { V *q = t; return q->v; } \\
template <class T> struct Dependent : T { int g() { return sizeof(V) == sizeof(int[3]); } }; \\
inline int by_default(V x = V()) { try { throw x; } catch (V &e) { return e.v; } } \\
using Alias = V; \\
inline int in_lambda(User &u) { return [](const V &x) { return x.v; }(static_cast<V &>(u)); }
#define PASS(C, V) GET_ONLY(C, V)
#define GET_ONLY(C, V) V *C::get() { V *p = this; return p; }
#define LIST(C, ...) __VA_ARGS__ *C::get() { __VA_ARGS__ *p = this; return p; }
template <class T> struct Box { typedef T type; };
struct Unrelated { struct Value { char c; }; };";
    let test = "legacy::in_function(u)->v == 3 && legacy::in_member_name(u) == 8
    && legacy::Holds().in_class() && legacy::Trait<legacy::Value>::id == 2
    && legacy::in_template(&u) == 3 && legacy::Dependent<Unrelated>().g() == 1
    && legacy::by_default() == 3 && legacy::in_lambda(u) == 3 && legacy::Alias().v == 3
    && legacy::Passed().get()->v == 3 && legacy::Listed().get()->v == 3
    && legacy::Boxed().get()->v == 3 && legacy::inner::Far().get()->v == 3 && second() == 3";
    let files = with(
        program(more, test),
        "u.h",
        "inline GET(User, Value)\n",
        "class Passed : public Value { public: Value *get(); };
class Listed : public Value { public: Value *get(); };
class Boxed : public Value { public: Value *get(); };
inline GET(User, Value)
inline PASS(Passed, Value)
inline LIST(Listed, Value)
inline GET_ONLY(Boxed, Box<Value>::type)
",
    );
    let mut files = with(files, "m.cpp", "#include \"u.h\"", "#include \"w.h\"\nint second();");
    let far = "#pragma once\n#include \"u.h\"
namespace legacy::inner {
class Far : public Value { public: Value *get(); };
inline GET_ONLY(Far, Value)
}
";
    let second = "#include \"w.h\"\nint second() { return legacy::inner::Far().get()->v; }\n";
    files.extend([("w.h", far.into()), ("n.cpp", second.into())]);
    for standard in STANDARDS {
        for options in [ENGINE, LADDERS] {
            let run = migrate(standard, "places", &files, options);
            let lines = [
                "inline GET(User, ::legacy::Value)",
                "inline PASS(Passed, ::legacy::Value)",
                "inline LIST(Listed, ::legacy::Value)",
                "inline GET_ONLY(Boxed, Box<::legacy::Value>::type)",
                "inline GET_ONLY(Far, ::legacy::Value)",
            ];
            assert_writes(&run, standard, &lines);
            assert_eq!(rooted(&run), (5, 5), "{standard}");
        }
    }
}

/// `Value` moves and `User` stays.
#[test]
fn an_argument_that_names_a_mover_gets_the_rooted_text() {
    let files = with(program("", "true"), "dep/dep.h", "class Value;", "class User;");
    for standard in STANDARDS {
        for options in [ENGINE, LADDERS] {
            let run = migrate(standard, "mover", &files, options);
            assert_writes(&run, standard, &["inline GET(User, ::acme::Value)"]);
            assert_eq!(rooted(&run), (1, 1));
        }
    }
}

/// The first use needs no path, and a later one does.
#[test]
fn an_argument_whose_first_use_needs_no_path_gets_the_rooted_text() {
    let files = with(
        program("", "legacy::outer(u)->v == 3"),
        "a.h",
        GET,
        "#define GET(C, V) auto C::get() -> V * { V *p = this; return p; } \\
inline V *outer(C &c) { V *p = &c; return p; }",
    );
    for standard in STANDARDS {
        for options in [ENGINE, LADDERS] {
            let run = migrate(standard, "first-use", &files, options);
            assert_writes(&run, standard, &["inline GET(User, ::legacy::Value)"]);
            assert_eq!(rooted(&run), (1, 1));
        }
    }
}

/// Where all uses take one shorter text, that text is written as before.
#[test]
fn uses_that_agree_keep_the_shorter_text() {
    let files = with(
        program("", "outside(u)->v == 3"),
        "m.cpp",
        "int main",
        "#define OUTSIDE(V) V *outside(V &x) { V *p = &x; return p; }
OUTSIDE(legacy::User)
int main",
    );
    let files = with(files, "u.h", "GET(User, Value)", "Value *User::get() { return this; }");
    for standard in STANDARDS {
        for options in [ENGINE, LADDERS, ORDINARY] {
            let run = migrate(standard, "agree", &files, options);
            assert_writes(&run, standard, &["OUTSIDE(acme::User)"]);
            if options != ORDINARY {
                assert_eq!(rooted(&run), (0, 0));
            }
        }
    }
}

/// The rooted text would change the string, so it is not offered, and the
/// report says that the argument is stringized. This also holds if only
/// another reader makes a string of it, with other uses of the name beside it
/// or with none.
#[test]
fn a_stringized_argument_is_not_offered_the_rooted_text() {
    const TEXT: &str = "inline int text() { return sizeof(#V); }";
    let same = program(TEXT, "legacy::text() == 6");
    let second = "#define LOUD\n#include \"u.h\"\nint second() { return legacy::text(); }\n";
    let other = |get: &str| {
        let either = format!("#ifdef LOUD\n#define GET(C, V) {get} {TEXT}\n#else\n{GET}\n#endif\n");
        let mut files = with(program("", "second() == 6"), "a.h", GET, &either);
        files = with(files, "m.cpp", "int main", "int second();\nint main");
        files.push(("n.cpp", second.into()));
        files
    };
    let beside = other("V *C::get() { V *p = this; return p; }");
    let alone = other("int unused();");
    for (tag, files) in [("same", same), ("beside", beside), ("alone", alone)] {
        for run in assert_refused(&format!("string-{tag}"), &files, 0) {
            let sites = sites(&run, "stringized");
            let [(classes, 0)] = &sites[..] else { panic!("{tag}: {sites:?}") };
            assert!(classes.contains(&"uses_disagree"), "{tag}: {classes:?}");
        }
    }
}

/// The `#` stands in a macro that gets the argument from the first one: alone,
/// as one of several arguments, or as part of a list. Each text that reaches a
/// `#` counts, in this reader and in another one.
#[test]
fn an_argument_that_is_passed_on_to_a_string_is_not_offered_the_rooted_text() {
    const BOX: &str = "template <class T> struct Box { typedef T type; };";
    let macros = "#define TEXT(x) #x\n#define SV(...) #__VA_ARGS__\n";
    let cases = [
        ("alone", "Value", "TEXT(V)", 6),
        ("first-of-a-list", "Value", "SV(V, C)", 12),
        ("last-of-a-list", "Value", "SV(C, V)", 12),
        ("longer", "Box<Value>::type", "#V", 17),
        ("longer-passed-on", "Box<Value>::type", "TEXT(V)", 17),
    ];
    for (tag, argument, string, size) in cases {
        let text = format!("inline int text() {{ return sizeof({string}); }}");
        let same = program(&text, &format!("legacy::text() == {size}"));
        let either =
            format!("#ifdef LOUD\n#define GET(C, V) int unused(); {text}\n#else\n{GET}\n#endif\n");
        let mut other = with(program("", &format!("second() == {size}")), "a.h", GET, &either);
        other = with(other, "m.cpp", "int main", "int second();\nint main");
        let second = "#define LOUD\n#include \"u.h\"\nint second() { return legacy::text(); }\n";
        other.push(("n.cpp", second.into()));
        for (reader, files) in [("same", same), ("other", other)] {
            let files =
                with(files, "a.h", "#pragma once\n", &format!("#pragma once\n{macros}{BOX}\n"));
            let files = with(files, "u.h", "GET(User, Value)", &format!("GET(User, {argument})"));
            assert_refused(&format!("passed-{tag}-{reader}"), &files, 0);
        }
    }
}

/// Two arguments of one invocation are stringized as a list, and the one that
/// stands between them in the file is not.
#[test]
fn an_argument_between_two_stringized_ones_gets_the_rooted_text() {
    const BETWEEN: &str = "#define SV(...) #__VA_ARGS__
#define GET(C, V, D) V *C::get() { V *p = this; return p; } \\
inline int text() { return sizeof(SV(C, D)); }";
    let files = with(program("", "legacy::text() == 8"), "a.h", GET, BETWEEN);
    let files = with(files, "u.h", "GET(User, Value)", "GET(User, Value, 1)");
    for standard in STANDARDS {
        for options in [ENGINE, LADDERS] {
            let run = migrate(standard, "between", &files, options);
            assert_writes(&run, standard, &["inline GET(User, ::legacy::Value, 1)"]);
            assert_eq!(rooted(&run), (1, 1));
        }
    }
}

/// Kiln records no text of an argument that `__VA_OPT__` delivers, so nothing
/// is offered.
#[test]
fn an_argument_that_va_opt_delivers_is_not_offered_the_rooted_text() {
    let list = "#define GET(C, ...) __VA_OPT__(__VA_ARGS__) *C::get() \\
{ __VA_ARGS__ *p = this; return p; }";
    let inside = with(program("", "true"), "a.h", GET, list);
    let via = format!("{GET}\n#define VIA(V, C, ...) __VA_OPT__(GET(C, V))");
    let via = with(program("", "true"), "a.h", GET, &via);
    let via = with(via, "u.h", "GET(User, Value)", "VIA(Value, User, 1)");
    for (tag, files) in [("inside", inside), ("via", via)] {
        assert_refused(&format!("va-opt-{tag}"), &files, 0);
    }
}

/// `::legacy::Value##Ref` names an entity here, so the image would build. The
/// record of the paste decides before anything is offered.
#[test]
fn a_pasted_argument_is_not_offered_the_rooted_text() {
    const PASTED: &str = "inline int pasted() { return V##Ref().r; }";
    let declared = "class Value;\nstruct ValueRef { int r = 6; };";
    let same = program(PASTED, "legacy::pasted() == 6");
    let either =
        format!("#ifdef PASTE\n#define GET(C, V) int unused(); {PASTED}\n#else\n{GET}\n#endif\n");
    let mut other = with(program("", "second() == 6"), "a.h", GET, &either);
    other = with(other, "m.cpp", "int main", "int second();\nint main");
    let second = "#define PASTE\n#include \"u.h\"\nint second() { return legacy::pasted(); }\n";
    other.push(("n.cpp", second.into()));
    for (tag, files) in [("same", same), ("other", other)] {
        let files = with(files, "dep/dep.h", "class Value;", declared);
        assert_refused(&format!("paste-{tag}"), &files, 0);
    }
}

/// The argument names the class that stays, and in one use another entity with
/// its name. No one text is right in both. The rooted text would build with
/// every compiler and give another value.
#[test]
fn an_argument_that_names_two_entities_is_not_published() {
    let twins = [
        (
            "private",
            "class Twin { struct Value { char c[7]; }; public: int g() { return sizeof(V); } };",
            7,
        ),
        (
            "inherited",
            "struct Base { struct Value { char c[7]; }; }; \
             struct Twin : Base { int g() { return sizeof(V); } };",
            7,
        ),
        (
            "same-size",
            "class Twin { struct Value { int v = 8; int pad[2]; }; public: int g() { return V().v; } };",
            8,
        ),
        ("local", "struct Twin { int g() { struct Value { char c[7]; }; return sizeof(V); } };", 7),
        ("variable", "struct Twin { int g() { char Value[7]; return sizeof(V); } };", 7),
    ];
    for (tag, twin, value) in twins {
        let files = program(twin, &format!("legacy::Twin().g() == {value}"));
        for run in assert_refused(&format!("twin-{tag}"), &files, 1) {
            // It was offered, and the comparison refused it.
            let reason = format!("{:?}", get_field(report(&run.summary), "judged_control"));
            assert!(reason.contains("Changed"), "{tag}: {reason}");
        }
        let wrong = with(files, "u.h", "GET(User, Value)", "GET(User, ::legacy::Value)");
        let root = test_root(&format!("argument-texts-wrong-{tag}"));
        for standard in STANDARDS {
            assert_eq!(by_gcc(&root, standard, &wrong), 9, "{tag}");
            assert_eq!(returns(oracle::oracle().link(), &root, standard, &wrong), 9, "{tag}");
        }
    }
}

/// Another reader stringizes the argument, and a third one gives the site the
/// text that all its own uses take. The site has a candidate, and not the
/// rooted one.
#[test]
fn a_declined_offer_is_not_reported_where_another_reader_gives_a_text() {
    let gets = format!(
        "#if defined LOUD
#define GET(C, V) int unused(); inline int text() {{ return sizeof(#V); }}
#elif defined OTHER
#define GET(C, V) V *other(C *c) {{ return c; }}
#else
{GET}
#endif"
    );
    let files = with(program("", "second() == 6 && third() == 3"), "a.h", GET, &gets);
    let mut files = with(files, "m.cpp", "int main", "int second();\nint third();\nint main");
    let second = "#define LOUD\n#include \"u.h\"\nint second() { return legacy::text(); }\n";
    let third = "#define OTHER\n#include \"u.h\"
int third() { legacy::User u; return legacy::other(&u)->v; }\n";
    files.push(("n.cpp", second.into()));
    files.push(("k.cpp", third.into()));
    for run in assert_refused("declined", &files, 0) {
        let sites = sites(&run, "stringized");
        assert_eq!(sites, [(vec!["uses_disagree", "contested", "stringized"], 1)]);
    }
}

/// Two arguments are offered the rooted text, and one use of the second names
/// another class. The reader is refused with both, and both are counted.
#[test]
fn two_offers_of_which_one_is_refused_are_both_counted() {
    let twin = "class Twin { struct Value { char c[7]; }; public: int g() { return sizeof(V); } };";
    let more = format!("\n#define TWIN(C, V) V *C::get() {{ V *p = this; return p; }} {twin}");
    let test = "legacy::Twin().g() == 7 && legacy::Second().get()->v == 3";
    let files = with(
        program(&more, test),
        "u.h",
        "inline GET(User, Value)\n",
        "class Second : public Value { public: Value *get(); };
inline GET(User, Value)
inline TWIN(Second, Value)
",
    );
    for run in assert_refused("two-offers", &files, 2) {
        assert_eq!(sites(&run, "rooted_argument").len(), 2);
    }
}

/// In one use the name is a value. The rooted text is offered, and the image
/// does not compile.
#[test]
fn an_argument_that_names_a_value_in_one_use_is_not_published() {
    let values = [
        ("local", "struct Twin { int g() { int Value = 4; return V + 1; } };"),
        (
            "template",
            "struct Twin { template <int Value> int h() { return V + 1; } int g() { return h<4>(); } };",
        ),
        ("enumerator", "struct Twin { enum { Value = 4 }; int g() { return V + 1; } };"),
    ];
    for (tag, twin) in values {
        let files = program(twin, "legacy::Twin().g() == 5");
        for run in assert_refused(&format!("value-{tag}"), &files, 1) {
            let reason = format!("{:?}", get_field(report(&run.summary), "judged_control"));
            assert!(reason.contains("not_parsed"), "{tag}: {reason}");
        }
    }
}

/// Places where a path cannot stand: the name that a declarator declares, a
/// label, a name after a qualifier or `~`, and a name that a path would join to
/// the type before it (`int ::legacy::Value::m()`). No text is offered. The
/// record of each place rules it out before the image is compared, and the
/// uses disagree, or the longer text crosses a token of another reading.
#[test]
fn a_use_that_takes_no_path_holds_the_argument() {
    let places = [
        (
            "member",
            "struct Holds { int V = 5; int g() { return V; } };",
            "legacy::Holds().g() == 5",
        ),
        ("parameter", "inline int f(int V) { return V; }", "legacy::f(5) == 5"),
        ("local", "inline int f() { int V = 5; return V; }", "legacy::f() == 5"),
        ("label", "inline int f() { goto V; V: return 5; }", "legacy::f() == 5"),
        (
            "tag",
            "namespace in { struct V { V() : k(5) {} int k; }; }",
            "legacy::in::Value().k == 5",
        ),
        (
            "after-a-qualifier",
            "struct Outer { struct Value { int k = 5; }; }; \
             inline int f() { return Outer::V().k; }",
            "legacy::f() == 5",
        ),
        (
            "after-a-type",
            "struct Friend { friend int V::m(); int k = 5; };",
            "legacy::Friend().k == 5",
        ),
        ("destructor", "inline int f() { V *q = new V(); q->~V(); return 5; }", "legacy::f() == 5"),
    ];
    for (tag, more, test) in places {
        let class = if tag == "after-a-type" { "crossing" } else { "uses_disagree" };
        for run in assert_refused(&format!("place-{tag}"), &program(more, test), 0) {
            let sites = sites(&run, class);
            let [(classes, 0)] = &sites[..] else { panic!("{tag}: {sites:?}") };
            assert_eq!(classes, &[class], "{tag}");
        }
    }
}

/// One use calls the function through a declaration in a block, which has a
/// default argument of its own. The rooted text names the same function and
/// takes the default of the declaration in the namespace, so the image would
/// build with every compiler and give another value. Where both declarations
/// give the same default, the text is published. Without the declaration in the
/// block the uses agree.
#[test]
fn an_argument_that_takes_the_default_of_a_block_declaration_is_not_published() {
    let files = |block: &str, value: i32| -> Files {
        let a = format!(
            "#pragma once\n#include \"dep/dep.h\"
namespace legacy {{ inline int pick(int a, int b = 1) {{ return a + b; }} }}
namespace legacy {{
#define CALL(F) inline int b() {{ {block} return F(1); }}
#include \"ops.def\"
#undef CALL
}}
"
        );
        let main = format!(
            "#include \"a.h\"
namespace legacy {{
#define CALL(F) int a() {{ return F(1); }}
#include \"ops.def\"
#undef CALL
}}
int main() {{ return legacy::a() == 2 && legacy::b() == {value} ? 7 : 9; }}\n"
        );
        vec![
            ("dep/dep.h", "#pragma once\nnamespace legacy { int a(); }\n".into()),
            ("ops.def", "CALL(pick)\n".into()),
            ("a.h", a),
            ("m.cpp", main),
        ]
    };
    let own = files("int pick(int, int = 5);", 6);
    for run in assert_refused("block-default", &own, 1) {
        let reason = format!("{:?}", get_field(report(&run.summary), "judged_control"));
        assert!(reason.contains("Changed"), "{reason}");
    }
    for standard in STANDARDS {
        let run = migrate(standard, "block-default-ordinary", &own, ORDINARY);
        assert_eq!(run.patch, "", "{:?}", run.summary);
        for options in [ENGINE, LADDERS] {
            for (tag, block, counts) in [
                ("same-block-default", "int pick(int, int = 1);", (1, 1)),
                ("no-block-default", "", (0, 0)),
            ] {
                let run = migrate(standard, tag, &files(block, 2), options);
                assert_writes(&run, standard, &["CALL(::acme::pick)"]);
                assert_eq!(rooted(&run), counts, "{tag}");
            }
        }
    }
    let wrong = with(own, "ops.def", "pick", "::legacy::pick");
    let root = test_root("argument-texts-wrong-block-default");
    for standard in STANDARDS {
        assert_eq!(by_gcc(&root, standard, &wrong), 9);
        assert_eq!(returns(oracle::oracle().link(), &root, standard, &wrong), 9);
    }
}
