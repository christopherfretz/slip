//! WP-858 (`docs/wp/WP-858.md`): a member of an unnamed namespace of a header
//! moves, and what uses it stays. The use is written with the path of the
//! named namespaces around it, and the judge decides whether that names the
//! same entity. Where it does not, the member stays with its user, and the
//! other declarations of its namespace block move (`spec/migrate.md` §11.5 and
//! §11.9).
//!
//! Each program returns 0 from the sources and from the published image, with
//! Clang 19, GCC 14, and GCC 13 where it is installed.
use super::reach_holds::{End, Ran, run};
use super::wp463_ladders::rows;
use super::wp571_split::{Run, migrate_limited};
use super::wp584_operators::write_image;
use super::wp630_flipped_value::hand_image;
use super::wp630_known_base::both_gcc;
use super::wp636_stays::{control, gccs};
use super::wp820_holds::origin;
use super::*;

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
const OPTIONS: &str = "llvm::Options";
const STAY: &str = "stay llvm::Options\n";
const FUNCTION: &str = "llvm::(anonymous namespace)::in_mask(int, unsigned int)";
const OTHER: &str = "llvm::other(int)";
/// The function that the class uses.
const IN_MASK: &str = "namespace {\nstatic inline bool in_mask(int v, unsigned m) \
                       { return (v & m) != 0; }\n}\n";

/// A class with the member function `call`, whose body has the use.
fn class(body: &str) -> String {
    format!(
        "class Options {{\n  unsigned core = 2;\npublic:\n  \
         bool call(int v) const {{ {body} }}\n}};\n"
    )
}

/// Two readers of a header with `text` in `llvm`, and a function that nothing
/// holds. The header begins with `head`.
fn program(head: &str, text: &str) -> Vec<(&'static str, String)> {
    let header = format!("#pragma once\n{head}namespace llvm {{\n{text}}}\n");
    let a = "#include \"opt.h\"\nint a() { return llvm::Options().call(3) ? 0 : 1; }\n";
    let main = "#include \"opt.h\"
namespace llvm { inline int other(int x) { return x; } }
int a();
int main() { return a() + (llvm::Options().call(3) ? 0 : 1) + llvm::other(0); }
";
    vec![("opt.h", header), ("a.cpp", a.into()), ("main.cpp", main.into())]
}

fn at(files: &[(&'static str, String)], tag: &str, policy: &str, on: bool, standard: &str) -> Ran {
    let files: Vec<_> = files.iter().map(|(path, text)| (*path, text.as_str())).collect();
    run(&format!("wp858-{tag}"), &files, policy, on, standard)
}

/// The first image is published: only `stayers` stay, and the use is `written`.
fn publishes(ran: &Ran, tag: &str, stayers: &[&str], movers: u64, written: &str) {
    let stayers = stayers.to_vec();
    let end = End { stop: "refusal_free", stayers, movers, plans: 1, judgments: 1 };
    assert_eq!(ran.end(), end, "{tag}: {}", ran.out);
    let patch = ran.patch();
    let added = patch.lines().filter(|line| line.starts_with('+'));
    assert!(added.into_iter().any(|line| line.contains(written)), "{tag}: {patch}");
}

/// A nested class whose inline member calls the function, with a parameter
/// that moves too. A class of a read-only header is a friend, so the outer
/// class stays without a policy.
const NESTED: &str = "#pragma once
#include \"dep/reader.h\"
namespace llvm {
struct Lang { int v = 3; };
namespace {
static inline bool in_mask(const Lang &l, unsigned m) { return (l.v & m) != 0; }
}
class Options {
  int n = 0;
public:
  struct Info {
    unsigned avail = 1, core = 2;
    bool available(const Lang &l) const { return l.v != 0; }
    bool is_core(const Lang &l) const { return available(l) && in_mask(l, core); }
  };
  Info info;
  friend class Reader;
};
}
";
const READER: &str = "#pragma once
namespace llvm {
class Options;
class Reader { public: template <class T> static int peek(const T &o) { return o.n; } };
}
";

/// Two readers of `header`, of which the first uses the nested class. The
/// second one returns the sum of `main` and what the first has.
fn nested(header: &str, main: &str) -> [(&'static str, String); 4] {
    let a = "#include \"opt.h\"
int a() { llvm::Lang l; llvm::Options o; return o.info.is_core(l) ? llvm::Reader::peek(o) : 1; }
";
    let main = format!(
        "#include \"opt.h\"
namespace llvm {{ inline int other(int x) {{ return x; }} }}
int a();
int main() {{ {main} + a() + llvm::other(0); }}
"
    );
    [
        ("dep/reader.h", READER.into()),
        ("opt.h", header.into()),
        ("a.cpp", a.into()),
        ("main.cpp", main),
    ]
}
const USES_NESTED: &str = "llvm::Lang l; llvm::Options o; return !o.info.is_core(l)";

/// On main the call stays as it was, no declaration that moves is around the
/// error, and all that the two readers read is held back.
#[test]
fn wp858_a_nested_class_that_stays_calls_the_function_that_moved() {
    let files = nested(NESTED, USES_NESTED);
    for standard in STANDARDS {
        for on in [false, true] {
            let ran = at(&files, "nested", "", on, standard);
            publishes(&ran, standard, &[], 3, "available(l) && mason::in_mask(l, core)");
            assert!(ran.patch().contains("+} namespace llvm { class Options {"), "{}", ran.patch());
        }
    }
}

/// The second reader names nothing of the class with the nested one.
#[test]
fn wp858_a_reader_that_does_not_use_the_nested_class_accepts_the_same_header() {
    let files = nested(NESTED, "return 0");
    for standard in STANDARDS {
        let ran = at(&files, "nested-one-user", "", false, standard);
        publishes(&ran, standard, &[], 3, "available(l) && mason::in_mask(l, core)");
    }
}

/// The function directly in the namespace: a run on main publishes it too, and
/// writes the same.
#[test]
fn wp858_a_function_directly_in_the_namespace_is_named_as_before() {
    let direct = NESTED.replace("namespace {\n", "").replace("}\nclass Options", "class Options");
    let files = nested(&direct, USES_NESTED);
    for standard in STANDARDS {
        let ran = at(&files, "nested-direct", "", false, standard);
        publishes(&ran, standard, &[], 3, "available(l) && ::mason::in_mask(l, core)");
    }
}

/// The second reader opens the header and names nothing of the class.
#[test]
fn wp858_a_reader_that_does_not_use_the_class_accepts_the_same_header() {
    let mut files = program("", &[IN_MASK, &class("return in_mask(v, core);")].concat());
    let main = "#include \"opt.h\"
namespace llvm { inline int other(int x) { return x; } }
int a();
int main() { return a() + llvm::other(0); }
";
    files[2].1 = main.into();
    for standard in STANDARDS {
        let ran = at(&files, "one-user", STAY, false, standard);
        publishes(&ran, standard, &[OPTIONS], 2, "mason::in_mask(v, core)");
    }
}

/// What is used, and from where: the declarations before the class, the body
/// of its member function, what is written, and how many units move.
const USES: &[(&str, &str, &str, &str, u64)] = &[
    ("static", IN_MASK, "return in_mask(v, core);", "return mason::in_mask(v, core);", 2),
    (
        "external",
        "namespace { bool in_mask(int v, unsigned m) { return (v & m) != 0; } }\n",
        "return in_mask(v, core);",
        "return mason::in_mask(v, core);",
        2,
    ),
    ("address", IN_MASK, "auto *p = &in_mask; return p(v, core);", "p = &mason::in_mask;", 2),
    (
        "overloads",
        "namespace { inline bool in_mask(int v, unsigned m) { return (v & m) != 0; }\n\
         inline bool in_mask(char, unsigned) { return false; } }\n",
        "return in_mask(v, core);",
        "return mason::in_mask(v, core);",
        3,
    ),
    (
        "template",
        "namespace { template <class T> bool in_mask(T v, unsigned m) \
         { return (v & m) != 0; } }\n",
        "return in_mask<int>(v, core);",
        "return mason::in_mask<int>(v, core);",
        2,
    ),
    (
        "class",
        "namespace { struct Mask { unsigned m; bool has(int v) const \
         { return (v & m) != 0; } }; }\n",
        "return Mask{core}.has(v);",
        "return mason::Mask{core}.has(v);",
        2,
    ),
    (
        "variable",
        "namespace { const unsigned mask = 2; }\n",
        "return core == mask && (v & mask) != 0;",
        "return core == mason::mask && (v & mason::mask) != 0;",
        2,
    ),
    // A named namespace in the unnamed one, and the reverse.
    (
        "named-inside",
        "namespace { namespace d { inline bool in_mask(int v, unsigned m) \
         { return (v & m) != 0; } } }\n",
        "return d::in_mask(v, core);",
        "return mason::d::in_mask(v, core);",
        2,
    ),
    (
        "named-around",
        "namespace d { namespace { inline bool in_mask(int v, unsigned m) \
         { return (v & m) != 0; } } }\n",
        "return d::in_mask(v, core);",
        "return mason::d::in_mask(v, core);",
        2,
    ),
];

#[test]
fn wp858_each_kind_of_member_is_named_from_a_class_that_stays() {
    for (tag, before, body, written, movers) in USES {
        let files = program("", &[*before, &class(body)].concat());
        for standard in STANDARDS {
            let ran = at(&files, tag, STAY, false, standard);
            publishes(&ran, tag, &[OPTIONS], *movers, written);
        }
    }
}

/// The call is written with the old namespace, and `sub::mason` is nearer to
/// it than the new one. Each reader can plan `mason::in_mask`, so no name is
/// refused, and it does not compile where `sub::mason` is declared. The judge
/// then takes `::mason::in_mask`, which the same path gives.
#[test]
fn wp858_a_name_that_a_nearer_namespace_hides_is_written_from_the_global_one() {
    let nearer = "namespace sub { namespace mason { struct Z; } }\n";
    let dependent = "class Options {\n  unsigned core = 2;\npublic:\n  template <class T> \
                     bool call(T v) const { return llvm::in_mask(v, core); }\n};\n";
    let plain = class("return llvm::in_mask(v, core);");
    let users = [("both", &*plain, true), ("one", &plain, false), ("template", dependent, true)];
    for (tag, user, both) in users {
        let head = format!("#pragma once\n{}", if both { nearer } else { "" });
        let mut files = program("", "");
        files[0].1 = format!("{head}namespace llvm {{\n{IN_MASK}}}\nnamespace sub {{\n{user}}}\n");
        for (_, text) in &mut files[1..] {
            *text = text.replace("llvm::Options", "sub::Options");
        }
        if !both {
            files[2].1.insert_str(0, nearer);
        }
        for standard in STANDARDS {
            let ran = at(&files, &format!("nearer-{tag}"), "", false, standard);
            let end =
                End { stop: "refusal_free", stayers: vec![], movers: 2, plans: 1, judgments: 2 };
            assert_eq!(ran.end(), end, "{tag}: {}", ran.out);
            let patch = ran.patch();
            assert!(patch.contains("return ::mason::in_mask(v, core);"), "{tag}: {patch}");
        }
    }
}

/// The reverse is as before: where the function is held, a class that calls it
/// is not given another name for it, and stays too.
#[test]
fn wp858_limit_a_class_stays_with_the_function_that_is_held() {
    let _back_out = back_out::back_out();
    let files = program("", &[IN_MASK, &class("return in_mask(v, core);")].concat());
    let policy = format!("stay {FUNCTION}\n");
    for standard in STANDARDS {
        let ran = at(&files, "reverse", &policy, false, standard);
        let stayers = vec![FUNCTION, OPTIONS];
        let end = End { stop: "refusal_free", stayers, movers: 1, plans: 2, judgments: 2 };
        assert_eq!(ran.end(), end, "{standard}: {}", ran.out);
    }
}

/// Another function of that name, directly in the destination.
const NAMESAKE: &str =
    "#pragma once\nnamespace mason { inline bool in_mask(int, unsigned) { return false; } }\n";

const BOTH: &[&str] = &["a.cpp", "main.cpp"];

/// The second plan holds the function alone, for the refused name. `stayers`
/// stay in the end. The ledger has that hold, and its origin is the rows of
/// `readers`, those that failed at the name.
fn held_for_its_name(ran: &Ran, tag: &str, stayers: &[&str], movers: u64, readers: &[&str]) {
    let (stop, judgments) = ("refusal_free", ran.end().judgments);
    let end = End { stop, stayers: stayers.to_vec(), movers, plans: 2, judgments };
    assert_eq!(ran.end(), end, "{tag}: {}", ran.out);
    // The trial switch has a row of its own before the first plan, without a unit.
    let stays = rows(control(&ran.summary), "stays").iter();
    let stays: Vec<_> = stays.filter(|stay| !rows(stay, "units").is_empty()).collect();
    let [stay] = stays[..] else { panic!("{tag}: {}", ran.out) };
    let units: Vec<_> = rows(stay, "units")
        .iter()
        .map(|unit| ["name", "reason"].map(|key| get_str(unit, key).unwrap()))
        .collect();
    assert_eq!(units, [[FUNCTION, "unnamed_view"]], "{tag}");
    assert!(rows(stay, "files").is_empty(), "{tag}: {stay:?}");
    held_for(&rows(control(&ran.summary), "holds")[0], tag, readers);
    let patch = ran.patch();
    assert!(patch.contains("+namespace mason { inline int other(int x)"), "{tag}: {patch}");
}

/// What the ledger says of a hold for the refused name.
fn held_for(hold: &Value, tag: &str, readers: &[&str]) {
    let text = |row, key| get_str(row, key).unwrap();
    let keys: Vec<_> =
        rows(hold, "keys").iter().map(|key| (text(key, "name"), text(key, "why"))).collect();
    assert_eq!(keys, [(FUNCTION, "unnamed_view")], "{tag}: {hold:?}");
    assert_eq!((get_u64(hold, "plan"), text(hold, "state")), (Some(2), "cleared"), "{tag}");
    let mut mains: Vec<_> = origin(hold).iter().map(|row| row.0).collect();
    mains.sort_unstable();
    mains.dedup();
    assert_eq!(mains, readers, "{tag}: {hold:?}");
}

/// Nothing else of the header stays, for it has nothing else.
fn stays_with_its_user(ran: &Ran, tag: &str, readers: &[&str]) {
    held_for_its_name(ran, tag, &[FUNCTION, OPTIONS], 1, readers);
    assert!(!ran.patch().contains("+++ opt.h"), "{tag}: {}", ran.patch());
}

/// A qualified name finds the namesake and never goes on into the unnamed
/// namespace. One reader that sees it is enough.
#[test]
fn wp858_a_function_with_a_namesake_in_the_destination_stays_with_its_user() {
    let _back_out = back_out::back_out();
    let text = [IN_MASK, &class("return in_mask(v, core);")].concat();
    let include = "#include \"dep/namesake.h\"\n";
    let mut both = program(include, &text);
    let mut one = program("", &text);
    one[2].1.insert_str(0, include);
    for (tag, files, readers) in
        [("namesake", &mut both, BOTH), ("namesake-in-one", &mut one, &["main.cpp"])]
    {
        files.push(("dep/namesake.h", NAMESAKE.into()));
        for standard in STANDARDS {
            for on in [false, true] {
                stays_with_its_user(&at(files, tag, STAY, on, standard), tag, readers);
            }
        }
    }
}

/// A third reader is rejected in the same image for another cause, a name that
/// a read-only macro writes. Its error is put on the invocation, whose place was
/// refused (WP-898), so the same plan answers it, for its own reason. In a macro
/// without parameters it has no place. Then it is not in the origin of the first
/// hold, and is answered by a later one.
#[test]
fn wp858_the_hold_answers_only_the_readers_that_failed_at_the_name() {
    let _back_out = back_out::back_out();
    let mut files = program("", &[IN_MASK, &class("return in_mask(v, core);")].concat());
    files[2].1.insert_str(0, "#include \"dep/namesake.h\"\n");
    let call = "#pragma once\nnamespace llvm {}\n#define CALL(F) llvm::F()\n";
    let third = "#include \"dep/call.h\"\nnamespace llvm { inline int h() { return 0; } }\n\
                 int third() { return CALL(h); }\n";
    files.extend([
        ("dep/namesake.h", NAMESAKE.into()),
        ("dep/call.h", call.into()),
        ("third.cpp", third.into()),
    ]);
    let mut bare = files.clone();
    bare[4].1 = "#pragma once\nnamespace llvm {}\n#define CALL_H llvm::h()\n".into();
    bare[5].1 = third.replace("CALL(h)", "CALL_H");
    let stayers = || vec![FUNCTION, OPTIONS, "llvm::h()"];
    for standard in STANDARDS {
        let ran = at(&bare, "third-bare", STAY, false, standard);
        let [first, second] = rows(control(&ran.summary), "holds") else { panic!("{}", ran.out) };
        held_for(first, standard, &["main.cpp"]);
        assert_eq!(origin(second), [("third.cpp", "diagnostic", None)], "{}", ran.out);
        let judgments = ran.end().judgments;
        let end = End { stop: "refusal_free", stayers: stayers(), movers: 1, plans: 3, judgments };
        assert_eq!(ran.end(), end, "{}", ran.out);

        let ran = at(&files, "third", STAY, false, standard);
        let [hold] = rows(control(&ran.summary), "holds") else { panic!("{}", ran.out) };
        let text = |key| ["name", "why"].map(|field| get_str(key, field).unwrap());
        let keys: Vec<_> = rows(hold, "keys").iter().map(text).collect();
        let want = [[FUNCTION, "unnamed_view"], ["llvm::h()", "refuted_name"]];
        assert_eq!(keys, want, "{}", ran.out);
        assert_eq!(get_str(hold, "state"), Some("cleared"), "{}", ran.out);
        let mut origin = origin(hold);
        origin.sort_unstable();
        let want = [
            ("main.cpp", "binding", None),
            ("main.cpp", "finding", Some("Changed")),
            ("third.cpp", "diagnostic", None),
        ];
        assert_eq!(origin, want, "{}", ran.out);
        let end = End {
            stop: "refusal_free",
            stayers: stayers(),
            movers: 1,
            plans: 2,
            judgments: ran.end().judgments,
        };
        assert_eq!(ran.end(), end, "{}", ran.out);
    }
}

/// The function and its user stay, and both readers already declare the
/// destination. `q` moves, in a block of its own and also between the two in
/// their block: the front end certifies that split since WP-802. Before, `q`
/// stayed in the second case.
#[test]
fn wp858_the_rest_of_the_namespace_block_moves_without_the_function() {
    let _back_out = back_out::back_out();
    let q = "inline int q(int x) { return x; }\n";
    let user = class("return in_mask(v, core) && q(v) == v;");
    let include = "#include \"dep/namesake.h\"\n";
    let one = program(include, &[IN_MASK, q, &user].concat());
    let own = format!("{include}namespace llvm {{\n{q}}}\n");
    let two = program(&own, &[IN_MASK, &user].concat());
    for (tag, mut files) in [("block", one), ("two", two)] {
        files.push(("dep/namesake.h", NAMESAKE.into()));
        for standard in STANDARDS {
            let ran = at(&files, &format!("rest-{tag}"), STAY, false, standard);
            held_for_its_name(&ran, tag, &[FUNCTION, OPTIONS], 2, BOTH);
            let call = "in_mask(v, core) && ::mason::q(v) == v;";
            assert!(ran.patch().contains(call), "{tag}: {}", ran.patch());
        }
    }
}

/// No name is written in the body of a macro for a member of an unnamed
/// namespace, so the function stays where the class does.
#[test]
fn wp858_a_function_that_a_macro_body_names_stays_with_its_user() {
    let _back_out = back_out::back_out();
    let text = [IN_MASK, &class("return IN(v);")].concat();
    let files = program("#define IN(v) in_mask(v, core)\n", &text);
    for standard in STANDARDS {
        stays_with_its_user(&at(&files, "macro", STAY, false, standard), standard, BOTH);
    }
}

/// The image that no run may publish, by hand: `mason::in_mask` is the
/// namesake there, builds with every compiler, and returns another value.
#[test]
fn wp858_a_call_of_the_namesake_is_refused() {
    let source = format!(
        "#include \"dep/dep.h\"\nnamespace legacy {{\n{IN_MASK}}}\n\
         int main() {{ return legacy::in_mask(3, 2) ? 0 : 1; }}\n"
    );
    let gcc = both_gcc();
    for standard in STANDARDS {
        let hand = |tag: &str, dependency: &str| {
            let tag = format!("wp858-{tag}-{standard}");
            let (verdict, findings, values) = hand_image(&gcc, &tag, standard, &source, dependency);
            assert_eq!(values.len(), gcc.len() + 1);
            (verdict, findings, values)
        };
        let (verdict, findings, values) = hand("alone", "");
        assert_eq!((verdict.as_str(), findings), ("verified", vec![]), "{standard}");
        assert!(values.iter().all(|&value| value == 0), "{standard}: {values:?}");
        let (verdict, findings, values) = hand("namesake", &NAMESAKE.replace("mason", "acme"));
        assert_eq!(verdict, "not_verified", "{standard}");
        assert!(findings.contains(&"changed main()".to_owned()), "{standard}: {findings:?}");
        assert!(values.iter().all(|&value| value == 1), "{standard}: {values:?}");
    }
}

/// Not cured, and not a matter of the unnamed namespace: a call that depends on
/// a template parameter keeps its text also where the function is directly in
/// `llvm`, and no name is refused for it.
#[test]
fn wp858_limit_a_dependent_call_holds_all_that_its_readers_read() {
    let _back_out = back_out::back_out();
    let direct = IN_MASK.replace("namespace {\n", "").replace("}\n}\n", "}\n");
    let user = "class Options {\n  unsigned core = 2;\npublic:\n  template <class T> \
                bool call(T v) const { return in_mask(v, core); }\n};\n";
    let function = "llvm::in_mask(int, unsigned int)";
    for (tag, before, function) in
        [("dependent", IN_MASK, FUNCTION), ("dependent-direct", &direct, function)]
    {
        let files = program("", &[before, user].concat());
        for standard in STANDARDS {
            let ran = at(&files, tag, STAY, false, standard);
            let mut stayers = vec![function, OPTIONS, OTHER];
            stayers.sort_unstable();
            let end = ran.end();
            assert_eq!((end.stop, end.stayers), ("base_verified", stayers), "{tag}");
        }
    }
}

/// Not cured: a name in the argument of a macro that does not stringize it gets
/// no candidate, so the function stays with its user. Directly in `llvm` it
/// moves. In a stringized argument (`assert`) the call is respelled through the
/// argument offer, and the string changes with it.
#[test]
fn wp858_known_limit_a_call_in_a_macro_argument_holds_the_function() {
    let _back_out = back_out::back_out();
    let head = "#define ID(x) (x)\n";
    let user = class("return ID(in_mask(v, core));");
    let files = program(head, &[IN_MASK, &user].concat());
    let direct = IN_MASK.replace("namespace {\n", "").replace("}\n}\n", "}\n");
    let direct = program(head, &[&*direct, &user].concat());
    for standard in STANDARDS {
        stays_with_its_user(&at(&files, "argument", STAY, false, standard), standard, BOTH);
        let ran = at(&direct, "argument-direct", STAY, false, standard);
        publishes(&ran, standard, &[OPTIONS], 2, "ID(::mason::in_mask(v, core))");
    }
}

/// Not cured: an operator that is written as one has no name to respell, and
/// one in an unnamed namespace holds all that its readers read. Directly in
/// `llvm` it is found by its argument, and moves.
#[test]
fn wp858_known_limit_an_operator_holds_all_that_its_readers_read() {
    const PLUS: &str = "llvm::(anonymous namespace)::operator+(llvm::V, int)";
    let _back_out = back_out::back_out();
    let class = class("return ((V{v} + 0) & core) != 0;");
    let plus = "inline int operator+(V a, int b) { return a.x + b; }\n";
    let text = |plus: &str| format!("struct V {{ int x; }};\n{plus}{class}");
    let files = program("", &text(&format!("namespace {{\n{plus}}}\n")));
    let direct = program("", &text(plus));
    for standard in STANDARDS {
        let ran = at(&files, "operator", STAY, false, standard);
        let end = ran.end();
        let stayers = vec![PLUS, OPTIONS, "llvm::V", OTHER];
        assert_eq!((end.stop, end.stayers), ("base_verified", stayers), "{standard}");
        let ran = at(&direct, "operator-direct", STAY, false, standard);
        publishes(&ran, standard, &[OPTIONS], 3, "((::mason::V{v} + 0) & core)");
    }
}

/// Two readers of a header with `head` and a class that stays, whose member
/// function has the statements `body`. A run from `legacy` to `acme`.
fn in_an_argument(tag: &str, flags: &[&str], head: &str, body: &str) -> Run {
    let user = class(body);
    let header = format!("#pragma once\n{head}namespace legacy {{\n{IN_MASK}{user}}}\n");
    let a = "#include \"opt.h\"\nint a() { return legacy::Options().call(3) ? 0 : 1; }\n";
    let main = "#include \"opt.h\"\nint a();\n\
                int main() { return a() + (legacy::Options().call(3) ? 0 : 1); }\n";
    let tag = format!("wp858-argument-{tag}-{}", flags[0].trim_start_matches("-std="));
    let options = ["--judged-control", "--closed-world"];
    let extra = [("opt.h", &*header), ("a.cpp", a)];
    let run = migrate_limited("40", flags, &tag, main, &extra, "stay legacy::Options\n", &options);
    assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
    let census = get_field(&run.summary, "stayer_census").unwrap();
    let stayers: Vec<_> = rows(census, "rows").iter().map(|row| get_str(row, "name")).collect();
    assert_eq!((stayers, get_u64(census, "movers")), (vec![Some("legacy::Options")], Some(1)));
    run
}

/// What the program prints, from the sources and from the published image, with
/// `flags` and each compiler. It returns 0.
fn prints(run: &Run, flags: &[&str]) -> [Vec<String>; 2] {
    let image = write_image(&run.root, get_str(&run.summary, "overlay").unwrap());
    let src = run.root.join("src");
    for file in ["opt.h", "a.cpp", "m.cpp"] {
        if !image.join(file).exists() {
            fs::copy(src.join(file), image.join(file)).unwrap();
        }
    }
    let program = run.root.join("prog");
    [src, image].map(|dir| {
        let compilers = [oracle::oracle().link()].into_iter().chain(gccs());
        let printed = compilers.map(|mut compiler| {
            compiler.args(flags).args([dir.join("a.cpp"), dir.join("m.cpp")]);
            let out = compiler.arg("-o").arg(&program).output().unwrap();
            let said = String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success(), "{compiler:?}: {said}\n{}", run.patch);
            let out = proc::program(&program).output().unwrap();
            assert_eq!(out.status.code(), Some(0), "{compiler:?}: {}", run.patch);
            String::from_utf8(out.stdout).unwrap()
        });
        printed.collect()
    })
}

/// A macro that makes a string of its argument. The call is respelled through
/// the argument, and the string changes with it, as for each name in such an
/// argument. The comparison accepts the string of such an argument (WP-713 §4).
#[test]
fn wp858_a_call_in_a_stringized_argument_is_written_with_its_string() {
    let show = "#include <cstdio>\n#define SHOW(x) ((x) && puts(#x) >= 0)\n";
    let programs = [
        ("assert", "#include <cassert>\n", "assert(", "; return true;", ["", ""]),
        ("show", show, "return SHOW(", ";", ["in_mask(3, core)\n", "::acme::in_mask(3, core)\n"]),
    ];
    for (tag, head, open, rest, [before, after]) in programs {
        for standard in STANDARDS {
            let flags = [&*format!("-std={standard}")];
            let run = in_an_argument(tag, &flags, head, &format!("{open}in_mask(3, core)){rest}"));
            let written = format!("{open}::acme::in_mask(3, core)){rest}");
            assert!(run.patch.contains(&written), "{tag}: {}", run.patch);
            // Both readers call the member function.
            for (printed, line) in prints(&run, &flags).iter().zip([before, after]) {
                assert!(printed.iter().all(|text| *text == line.repeat(2)), "{tag}: {printed:?}");
            }
        }
    }
}

/// With `NDEBUG` the preprocessor drops the argument, and no reader parses the
/// call.
#[test]
fn wp858_an_argument_that_ndebug_drops_keeps_its_text() {
    let body = "assert(in_mask(3, core)); return true;";
    for standard in STANDARDS {
        let flags = [&*format!("-std={standard}"), "-DNDEBUG"];
        let run = in_an_argument("ndebug", &flags, "#include <cassert>\n", body);
        assert!(!run.patch.contains("acme::in_mask"), "{}", run.patch);
        assert!(prints(&run, &flags).iter().flatten().all(String::is_empty));
    }
}

/// Not a matter of the unnamed namespace: a macro opens the block, and a directive
/// beside the function keeps the cuts inside the unnamed namespace (WP-932), where the
/// block cannot be split. The class stays, and all beside it too. Without the directive
/// the cuts go around the unnamed namespace, and `q` moves.
#[test]
fn wp858_known_limit_a_block_that_a_macro_opens_stays_whole() {
    let _back_out = back_out::back_out();
    let q = "inline int q(int x) { return x; }\n";
    let user = class("return in_mask(v, core) && q(v) == v;");
    let head = "#include \"dep/namesake.h\"\n#define BEGIN namespace llvm {\n#define END }\n";
    let split = IN_MASK.replacen("{\n", "{\n#define BESIDE 1\n", 1);
    assert_ne!(split, IN_MASK);
    for (tag, in_mask) in [("macro-block", &*split), ("macro-block-around", IN_MASK)] {
        let whole = tag == "macro-block";
        let header = format!("#pragma once\n{head}BEGIN\n{in_mask}{q}{user}END\n");
        let mut files = program("", "");
        files[0].1 = header;
        files[2].1 = files[2]
            .1
            .replace(" + llvm::other(0)", "")
            .replace("namespace llvm { inline int other(int x) { return x; } }\n", "");
        files.push(("dep/namesake.h", NAMESAKE.into()));
        for standard in STANDARDS {
            let ran = at(&files, tag, STAY, false, standard);
            let end = ran.end();
            if !whole {
                let end = (end.stop, end.stayers, end.movers);
                assert_eq!(end, ("refusal_free", vec![FUNCTION, OPTIONS], 1), "{}", ran.patch());
                assert!(ran.patch().contains("+} namespace mason { inline int q(int x)"));
                continue;
            }
            let stayers = vec![FUNCTION, OPTIONS, "llvm::q(int)"];
            assert_eq!((end.stop, end.stayers, end.movers), ("base_verified", stayers, 0));
            let census = get_field(&ran.summary, "stayer_census").unwrap();
            for name in [FUNCTION, "llvm::q(int)"] {
                let row =
                    rows(census, "rows").iter().find(|row| get_str(row, "name") == Some(name));
                assert_eq!(get_str(row.unwrap(), "rule"), Some("-:macro_body"), "{census:?}");
            }
        }
    }
}
