//! The front end's symbols by the keys of the walk (`slip_digest::symbols`,
//! WP-713), at C++17, 20 and 23 and at both clang levels.

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

use std::collections::BTreeSet;

use slip_digest::map::with_input;
use slip_digest::symbols::{Asked, GIVEN_OBJECTS, GIVEN_TEXTS};
use slip_digest::{Detail, Options, Output, ReadOnly, digest};
use slip_kiln::unit_symbols::{Family, compiler_of};
use slip_kiln::{ParseOptions, parse_observer_with};
use slip_model::keys::{KeyKind, Rule, RuleTable};
use slip_model::migrate::MigrateRule;
use slip_model::migrate::symbols::SymbolRole as R;
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Status};

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
/// Clang level 19 and 22 (`spec/model.md`: any word but `clang++-19`).
const COMPILERS: [&str; 2] = ["clang++-19", "g++"];

fn scratch() -> case_scratch::Scratch {
    case_scratch::Scratch::in_test_root_or_temp("slip-digest-symbols")
        .unwrap()
        .canonicalized()
        .unwrap()
}

fn walk(text: &str, argv: &[&str], rule: Option<(&str, &str)>, symbols: bool) -> Output {
    walk_in(&scratch(), text, argv, rule, symbols)
}

fn rule_of((from, to): (&str, &str)) -> Rule {
    MigrateRule::parse(from, to).unwrap().to_key_rule()
}

fn walk_in(
    dir: &std::path::Path,
    text: &str,
    argv: &[&str],
    rule: Option<(&str, &str)>,
    symbols: bool,
) -> Output {
    // The rules that lead to the image, or the image's own back.
    walk_for(dir, text, argv, rule, symbols.then(|| rule_of(rule.unwrap_or(("legacy", "acme")))))
}

/// The walk under `rule`, with the names that `touch` can change if given, for
/// the compiler that the command says: `clang` is clang 22, the level of a
/// program without a version.
fn walk_for(
    dir: &std::path::Path,
    text: &str,
    argv: &[&str],
    rule: Option<(&str, &str)>,
    touch: Option<Rule>,
) -> Output {
    let compiler = match argv[0] {
        "clang++-19" => (Family::Clang, 19),
        "clang" => (Family::Clang, 22),
        _ => (Family::Gnu, 14),
    };
    walk_by(dir, text, argv, compiler, rule, touch)
}

/// The same for the compiler `family` of version `major`.
fn walk_by(
    dir: &std::path::Path,
    text: &str,
    argv: &[&str],
    (family, major): (Family, u32),
    rule: Option<(&str, &str)>,
    touch: Option<Rule>,
) -> Output {
    let touch = touch.map(|rule| RuleTable::new(vec![rule]).unwrap());
    let in_c = argv[0] == "clang";
    let file = if in_c { "m.c" } else { "m.cpp" };
    std::fs::write(dir.join(file), text).unwrap();
    let observer = Observer {
        id: Digest([5; 32]),
        command: Command {
            directory: dir.to_str().unwrap().as_bytes().to_vec(),
            argv: argv.iter().chain(&["-c", file]).map(|a| a.as_bytes().to_vec()).collect(),
            env: Vec::new(),
        },
        language: if in_c { Language::C } else { Language::Cxx },
        main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
        cost_hint: 1,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    };
    let asked = |touch| Asked {
        touch,
        compiler: compiler_of(&observer.command, family, major),
        level: slip_kiln::clang_level(&observer.command),
    };
    let rules = rule.map(rule_of);
    let rules = RuleTable::new(rules.into_iter().collect()).unwrap();
    let options = Options {
        rules: &rules,
        read_only: ReadOnly::NO_FILE,
        existing: &[],
        existing_local: &[],
        existing_openings: &[],
        detail: Detail::None,
        names: false,
        rule_use: false,
        reach_net: false,
        owned_lists: false,
        symbols: touch.as_ref().map(asked),
        tokens: &[],
    };
    let parse = ParseOptions::default();
    let (shard, read) = parse_observer_with(&observer, Phase::Map, 0, parse, |unit| {
        with_input(unit, &<[u8]>::to_vec, |input| digest(input, &options)).unwrap()
    })
    .unwrap();
    assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
    let read = read.unwrap();
    // Some kept names of g++ are proposals, and none of clang (WP-852).
    let of_classes = read.symbols.iter().filter(|s| {
        s.always && matches!(s.row.role, R::Vtable | R::Vtt | R::TypeInfo | R::TypeInfoName)
    });
    let of_classes = if family == Family::Gnu { of_classes.count() as u64 } else { 0 };
    assert_eq!(counter(&read, "proposed.not_asked"), of_classes);
    let unlisted = counter(&read, "proposed.without_row");
    let most = if family == Family::Gnu { counter(&read, "rows") - of_classes } else { 0 };
    assert!(unlisted <= most, "{unlisted} {most}");
    read
}

fn named(output: &Output) -> Vec<(R, String)> {
    let name = |s: &[u8]| String::from_utf8(s.to_vec()).unwrap();
    let mut rows: Vec<_> =
        output.symbols.iter().map(|s| (s.row.role, name(&s.row.symbol))).collect();
    rows.sort();
    rows
}

fn counter(output: &Output, name: &str) -> u64 {
    let name = format!("digest.symbols.{name}");
    output.counters.iter().find(|c| c.name == name).map_or(0, |c| c.value)
}

/// The compiler for which the front end's list is read (WP-852).
const LISTED: &str = COMPILERS[0];

/// Whether clang++ 19 writes a symbol like this for the classes of these tests:
/// not the deleting variant of a destructor that is not virtual, and not the
/// group of the variants, at each of the three standards and with and without
/// optimisation. The list has no row for them; a proposal for g++ stays.
fn is_written(role: R) -> bool {
    !matches!(role, R::DeletingStructor | R::StructorComdat)
}

/// Asserts the rows of `text` in every form, under any rule.
fn rows(text: &str, want: &[(R, &str)]) -> Output {
    let mut all: Vec<_> = want.iter().map(|(r, s)| (*r, (*s).to_owned())).collect();
    all.sort();
    let mut last = None;
    for compiler in COMPILERS {
        let mut want = all.clone();
        want.retain(|(role, _)| compiler != LISTED || is_written(*role));
        for standard in STANDARDS {
            let out = walk(text, &[compiler, &format!("-std={standard}")], None, true);
            assert_eq!(named(&out), want, "{compiler} {standard}");
            assert_eq!(counter(&out, "rows") + counter(&out, "untouched"), want.len() as u64);
            assert_eq!((counter(&out, "panicked"), counter(&out, "unnamed")), (0, 0));
            last = Some(out);
        }
    }
    last.unwrap()
}

/// What clang++ 19, g++ 13 and g++ 14 write for `CLASSES` at each of the
/// three standards (`nm`, `_ZT[VTIS]` in `legacy`): the names are the same
/// nine times. `U` is only referred to.
const COMPILED: [(R, &str); 13] = [
    (R::TypeInfo, "_ZTIN6legacy12_GLOBAL__N_16hiddenE"), // d
    (R::TypeInfo, "_ZTIN6legacy3dynE"),                  // U
    (R::TypeInfo, "_ZTIN6legacy4leftE"),                 // D, g++ V
    (R::TypeInfo, "_ZTIN6legacy5plainE"),                // V
    (R::TypeInfoName, "_ZTSN6legacy12_GLOBAL__N_16hiddenE"), // r
    (R::TypeInfoName, "_ZTSN6legacy4leftE"),             // R, g++ V
    (R::TypeInfoName, "_ZTSN6legacy5plainE"),            // V
    (R::Vtt, "_ZTTN6legacy4leftE"),                      // D, g++ V
    (R::Vtable, "_ZTVN6legacy12_GLOBAL__N_16hiddenE"),   // d
    (R::Vtable, "_ZTVN6legacy3dynE"),                    // U
    (R::Vtable, "_ZTVN6legacy3optIbEE"),                 // U
    (R::Vtable, "_ZTVN6legacy4leftE"),                   // D, g++ V
    (R::Vtable, "_ZTVN6legacy6unusedE"),                 // none: nothing uses it
];

const CLASSES: &str = "\
namespace legacy {
struct dyn { virtual int k(); virtual ~dyn(); };
struct left : virtual dyn { int k() override; };
int left::k() { return 2; }
template <class T> struct opt { virtual T get() const { return T(); } virtual ~opt() {} };
extern template struct opt<bool>;
struct plain {};
struct unused { virtual int u() { return 1; } };
namespace { struct hidden { virtual int m() { return 1; } }; }
}
int use(int n) {
    legacy::left l;
    legacy::opt<bool> o;
    legacy::hidden h;
    legacy::dyn d;
    legacy::dyn *p = n ? &l : &d;
    if (n > 1) throw legacy::plain();
    return p->k() + o.get() + h.m();
}
";

#[test]
fn a_class_has_the_names_the_compilers_write() {
    let classes = [R::Vtable, R::Vtt, R::TypeInfo, R::TypeInfoName];
    for compiler in COMPILERS {
        for standard in STANDARDS {
            let out = walk(CLASSES, &[compiler, &format!("-std={standard}")], None, true);
            let ours: BTreeSet<_> =
                named(&out).into_iter().filter(|(r, _)| classes.contains(r)).collect();
            for (role, name) in COMPILED {
                assert!(ours.contains(&(role, name.to_owned())), "{compiler} {standard} {name}");
            }
            // Beyond them: a `type_info` for each class, used or not.
            let more: Vec<_> = ours
                .iter()
                .filter(|(r, n)| !COMPILED.contains(&(*r, n.as_str())))
                .map(|(_, n)| n.as_str())
                .collect();
            let want = [
                "_ZTIN6legacy3optIbEE",
                "_ZTIN6legacy6unusedE",
                "_ZTSN6legacy3dynE",
                "_ZTSN6legacy3optIbEE",
                "_ZTSN6legacy6unusedE",
            ];
            assert_eq!(more, want, "{compiler} {standard}");
        }
    }
}

#[test]
fn a_function_or_variable_has_its_roles() {
    let text = "\
namespace legacy {
int f(int);
inline int f(int a) { return a; }
extern \"C\" int c(int);
int labelled() __asm__(\"other\");
static int own = 1;
int shared = own;
namespace { int hidden = 2; }
template <class T> T twice(T t) { return t + t; }
template <class T> T constant = T(1);
struct S { S(int); ~S(); int m() const; static int s; operator bool() const; };
int gone() = delete;
}
int use() { return legacy::twice(1) + legacy::constant<int> + legacy::f(1) + legacy::hidden; }
";
    rows(
        text,
        &[
            (R::Declaration, "_ZN6legacy1fEi"),
            (R::Declaration, "c"),
            (R::Declaration, "other"),
            (R::Declaration, "_ZN6legacyL3ownE"),
            (R::Declaration, "_ZN6legacy6sharedE"),
            (R::Declaration, "_ZN6legacy12_GLOBAL__N_16hiddenE"),
            (R::Declaration, "_ZN6legacy5twiceIiEET_S1_"),
            (R::Declaration, "_ZN6legacy8constantIiEE"),
            (R::Declaration, "_ZNK6legacy1S1mEv"),
            (R::Declaration, "_ZN6legacy1S1sE"),
            (R::Declaration, "_ZNK6legacy1ScvbEv"),
            (R::Declaration, "_Z3usev"),
            (R::CompleteStructor, "_ZN6legacy1SC1Ei"),
            (R::BaseStructor, "_ZN6legacy1SC2Ei"),
            (R::StructorComdat, "_ZN6legacy1SC5Ei"),
            (R::CompleteStructor, "_ZN6legacy1SD1Ev"),
            (R::BaseStructor, "_ZN6legacy1SD2Ev"),
            (R::DeletingStructor, "_ZN6legacy1SD0Ev"),
            (R::StructorComdat, "_ZN6legacy1SD5Ev"),
            (R::TypeInfo, "_ZTIN6legacy1SE"),
            (R::TypeInfoName, "_ZTSN6legacy1SE"),
        ],
    );
}

/// The number of a lambda that only this unit names is given in the order in
/// which the names are written: `one` and `two` would each be `$_0` when
/// asked first.
#[test]
fn a_name_that_depends_on_the_order_has_a_row_only_from_the_list() {
    let text = "\
static auto one = [](int a) { return a; };
static auto two = [](int a) { return a + 1; };
int use(int a) { static int kept = 0; auto l = [](int b) { return b; }; return one(a) + two(a) + l(a) + ++kept; }
inline int each(int a) { auto l = [](int b) { return b; }; return l(a); }
int more() { return each(1); }
";
    for compiler in COMPILERS {
        for standard in STANDARDS {
            let out = walk(text, &[compiler, &format!("-std={standard}")], None, true);
            let names = named(&out);
            let holds = |s: &str| names.iter().any(|(_, n)| n == s);
            // Within one function the list knows the number that clang gives.
            let numbered: Vec<_> =
                names.iter().map(|(_, n)| &**n).filter(|n| n.contains('$')).collect();
            let known: &[&str] = if compiler == LISTED { &["_ZZ3useiENK3$_0clEi"] } else { &[] };
            assert_eq!(numbered, known, "{compiler} {standard}");
            // The number of a lambda in an inline function is the program's.
            assert!(holds("_ZZ4eachiENKUliE_clEi"), "{names:?}");
            assert!(!holds("_ZZ3useiE4kept"), "{names:?}");
            assert_eq!(counter(&out, "static_local"), 1);
            assert!(counter(&out, "numbered") >= 3, "{:?}", out.counters);
        }
    }
}

/// WP-915 §2: each declaration with a name of the assembler is counted but those of
/// functions, whatever its kind: a static local, which has no row, and what a
/// template gives.
#[test]
fn wp915_a_declaration_with_a_given_name_is_counted() {
    let counted = [
        "const char *f() { static const char a[] asm(\"x\") = \"y\"; return a; }",
        "static const char a[] asm(\"x\") = \"y\"; const char *f() { return a; }",
        "namespace legacy { extern int a asm(\"x\"); } int f() { return legacy::a; }",
        "extern int a; int f() { extern int a asm(\"x\"); return a; }",
        "struct S { static int a asm(\"x\"); }; int f() { return S::a; }",
        "template <class T> struct S { static int a asm(\"x\"); }; int f() { return S<int>::a; }",
        "inline auto f = [] { static int a asm(\"x\"); return ++a; }; int g() { return f(); }",
        "template <class T> int f(T) { static int a asm(\"x\"); return ++a; } int g() { return f(1); }",
        "template <class T> static int a asm(\"x\") = 1; int f() { return a<int>; }",
        "template <class T> static int a asm(\"x\") = 1; int f() { return 1; }",
        "template <class T> static const char a[2] = \"y\"; template <> const char a<int>[2] asm(\"x\") = \"z\";
const char *f() { return a<int>; }",
        "template <class T> static const char a[2] = \"y\";
template <class T> static const char a<T *>[2] asm(\"x\") = \"z\"; const char *f() { return a<int *>; }",
        // The front end does not record whether such a one has a name.
        "template <class T> constexpr char a[2] = \"y\"; template <> constexpr char a<int>[2] = \"z\";
const char *f() { return a<int>; }",
        "struct S { template <class T> static int a asm(\"x\"); }; int f() { return S::a<int>; }",
    ];
    let others = [
        "int f() asm(\"g\"); int g() { return f(); }",
        "template <class T> int f(T) asm(\"g\"); int g() { return f(1); }",
        "struct S { int f() asm(\"g\"); }; int g() { return S().f(); }",
        "int a; int f() { static int b; return a + ++b; }",
        "template <class T> static const char a[2] = \"y\"; const char *f() { return a<int>; }",
        "template <class T, class U> constexpr bool same = false; template <class T> constexpr bool same<T, T> = true;
template <> constexpr bool same<int, long> = true; bool f() { return same<int, int> && same<int, long>; }",
    ];
    let texts = counted.map(|t| (t, true)).into_iter().chain(others.map(|t| (t, false)));
    for (text, given) in texts {
        for compiler in COMPILERS {
            for standard in STANDARDS {
                let out = walk(text, &[compiler, &format!("-std={standard}")], None, true);
                let at = format!("{compiler} {standard}: {text}");
                assert_eq!(counter(&out, "given_objects") > 0, given, "{at}");
                assert_eq!(out.counters.iter().any(|c| c.name == GIVEN_OBJECTS), given, "{at}");
            }
        }
    }
}

/// WP-915 §2: an `asm` is counted where its text has the symbol of the name of a
/// type: at the scope of the file, in a function and in a template. Any other is
/// not, for the library has them too.
#[test]
fn wp915_an_asm_with_the_name_of_a_type_is_counted() {
    for (text, texts) in [
        ("asm(\"_ZTS1a: .string \\\"1a\\\"\");", 1),
        ("namespace legacy { asm(\"_ZT\" \"S1a:\"); }", 1),
        ("int f() { asm(\"_ZTS1a:\"); asm volatile(\"_ZTS1b:\" : : : \"memory\"); return 1; }", 2),
        ("template <class T> int f(T) { asm(\"_ZTS1a:\"); return 1; }", 1),
        ("asm(\"nop\"); int f() { asm(\"\" : : : \"memory\"); asm(\"_ZTI1a:\"); return 1; }", 0),
        ("const char *f() { return \"_ZTS1a:\"; }", 0),
    ] {
        for compiler in COMPILERS {
            for standard in STANDARDS {
                let out = walk(text, &[compiler, &format!("-std={standard}")], None, true);
                let at = format!("{compiler} {standard}: {text}");
                assert_eq!(counter(&out, "given_texts"), texts, "{at}");
                let written = out.counters.iter().any(|c| c.name == GIVEN_TEXTS);
                assert_eq!(written, texts > 0, "{at}");
            }
        }
    }
}

/// The keys of an image under the rule of verify are those of its source, so
/// each row of the one has its row in the other.
#[test]
fn the_rows_of_an_image_join_those_of_its_source() {
    let image = CLASSES.replace("legacy", "acme");
    for standard in STANDARDS {
        let argv = ["g++", &format!("-std={standard}")];
        let pre = walk(CLASSES, &argv, None, true);
        let post = walk(&image, &argv, Some(("acme", "legacy")), true);
        let joins =
            |o: &Output| o.symbols.iter().map(|s| (s.row.key, s.row.role)).collect::<Vec<_>>();
        assert_eq!(joins(&pre), joins(&post));
        let same: Vec<_> = pre
            .symbols
            .iter()
            .zip(&post.symbols)
            .filter(|(a, b)| a.row.symbol == b.row.symbol)
            .map(|(a, _)| std::str::from_utf8(&a.row.symbol).unwrap())
            .collect();
        // The deleting destructors use the runtime's `operator delete`.
        assert_eq!(same, ["_Z3usei", "_ZdlPvm"]);
        // The survey's rule, which maps the source, gives a mover another key.
        let survey = walk(CLASSES, &argv, Some(("legacy", "acme")), true);
        assert_ne!(joins(&survey), joins(&post));
    }
}

#[test]
fn the_rows_change_nothing_else() {
    // One directory: the output names its files.
    let dir = scratch();
    for rule in [None, Some(("legacy", "acme"))] {
        let argv = ["g++", "-std=c++23"];
        let without = walk_in(&dir, CLASSES, &argv, rule, false);
        assert!(without.symbols.is_empty());
        assert_eq!(counter(&without, "rows"), 0);
        let mut with = walk_in(&dir, CLASSES, &argv, rule, true);
        with.symbols.clear();
        with.owners = slip_model::migrate::symbols::Owners::default();
        with.counters.retain(|c| !c.name.starts_with("digest.symbols."));
        assert_eq!(with, without);
    }
}

#[test]
fn a_unit_in_c_has_plain_names() {
    let text = "static int own; int f(void) { return own; } struct s { int a; };";
    let out = walk(text, &["clang", "-std=c17"], None, true);
    let want = [(R::Declaration, "f"), (R::Declaration, "own")];
    assert_eq!(named(&out), want.map(|(r, n)| (r, n.to_owned())));
}

/// A variable that is automatic, a pattern, and a variable of C without a
/// name have no symbol. What a block declares and a namespace has does.
#[test]
fn a_variable_has_a_row_only_with_a_symbol_and_its_own_name() {
    let text = "\
namespace legacy {
template <class T> T pattern = T(1);
template <class T> struct W { static int count; };
template <class T> int W<T>::count = 0;
}
int use(int n) {
    int automatic = n;
    extern int elsewhere;
    auto twice = [n](auto a) { int inner = a; return inner + n; };
    return automatic + elsewhere + legacy::pattern<int> + legacy::W<int>::count + twice(1);
}
";
    for compiler in COMPILERS {
        for standard in STANDARDS {
            let out = walk(text, &[compiler, &format!("-std={standard}")], None, true);
            let names = named(&out);
            let names: Vec<_> =
                names.iter().filter(|(r, _)| *r == R::Declaration).map(|(_, n)| &**n).collect();
            let mut want =
                vec!["_Z3usei", "_ZN6legacy1WIiE5countE", "_ZN6legacy7patternIiEE", "elsewhere"];
            // The body of `twice`, a function. Clang numbers the closure, and
            // g++ 13 and 14 write the other name.
            let body = if compiler == LISTED {
                "_ZZ3useiENK3$_0clIiEEDaT_"
            } else {
                "_ZZ3useiENKUlT_E_clIiEEDaS_"
            };
            want.insert(3, body);
            assert_eq!(names, want, "{compiler} {standard}");
        }
    }
    let text = "int *p = (int[]){1, 2}; int f(void) { return *p + *(int[]){3}; }";
    let out = walk(text, &["clang", "-std=c17"], None, true);
    assert_eq!(named(&out), ["f", "p"].map(|n| (R::Declaration, n.to_owned())));
}

/// A name that the front end cannot form is none, and not a part of one.
#[test]
fn a_name_that_cannot_be_formed_has_no_row() {
    let text = "\
template <bool B> struct E { using type = int; };
template <class T> typename E<(__builtin_bit_cast(unsigned, T(1)) > 0)>::type f(T) { return 1; }
int g() { return f(1); }
";
    for compiler in COMPILERS {
        for standard in STANDARDS {
            let out = walk(text, &[compiler, &format!("-std={standard}")], None, true);
            let names = named(&out);
            let of = |role| names.iter().filter(move |(r, _)| *r == role).map(|(_, n)| &**n);
            assert_eq!(of(R::Declaration).collect::<Vec<_>>(), ["_Z1gv"], "{compiler} {standard}");
            assert_eq!(counter(&out, "unnamed"), 1, "{compiler} {standard}");
        }
    }
}

/// A signature whose substitution failed is no function of the program.
#[test]
fn a_failed_substitution_has_no_row() {
    let text = "\
template <class T> auto f(T t) -> decltype(t.none()) { return t.none(); }
int f(...) { return 1; }
int g() { return f(1); }
";
    rows(text, &[(R::Declaration, "_Z1fz"), (R::Declaration, "_Z1gv")]);
}

/// The names that the unit needs in any case, of `text` and of the image in
/// which `legacy` is `acme`: they join, and are the names that differ, the
/// given ones and those in `more`, which are the same.
fn touched(text: &str, want: &[(&str, &str)], more: &[&str]) {
    let image = text.replace("legacy", "acme");
    for compiler in COMPILERS {
        for standard in STANDARDS {
            let argv = [compiler, &format!("-std={standard}")];
            let pre = walk(text, &argv, None, true);
            let post = walk(&image, &argv, Some(("acme", "legacy")), true);
            let mut got = Vec::new();
            for (a, b) in pre.symbols.iter().zip(&post.symbols) {
                assert_eq!((a.row.key, a.row.role), (b.row.key, b.row.role));
                assert_eq!(a.always, b.always);
                // No name that differs is without its row.
                assert!(a.always || a.row.symbol == b.row.symbol, "{a:?}");
                if a.always && a.row.role == R::Declaration {
                    let name = |s: &[u8]| String::from_utf8(s.to_vec()).unwrap();
                    got.push((name(&a.row.symbol), name(&b.row.symbol)));
                }
            }
            assert_eq!(pre.symbols.len(), post.symbols.len());
            got.sort();
            let mut want = want.to_vec();
            want.extend(more.iter().map(|n| (*n, *n)));
            want.sort_unstable();
            let got: Vec<_> = got.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
            assert_eq!(got, want, "{compiler} {standard}");
        }
    }
}

#[test]
fn a_name_needs_its_row_for_whatever_it_is_made_of() {
    let text = "\
namespace legacy { struct S { int v; }; inline namespace v1 { struct I {}; } enum E { e }; }
namespace legacy { namespace inner { namespace { struct H {}; } struct N {}; } }
namespace other {
void parameter(legacy::S) {}
void deep(legacy::inner::N) {}
void hidden(legacy::inner::H) {}
void alias(const legacy::S *const *) {}
void member(int legacy::S::*) {}
void nested(void (*)(legacy::I)) {}
template <class T> struct T1 { void m() {} };
void argument(T1<T1<legacy::S>>) {}
template <class T> legacy::S result(T) { return {}; }
template <legacy::E> void value() {}
void untouched(int) {}
int variable;
legacy::S typed;
}
void use() {
    other::T1<legacy::S>().m();
    other::T1<int>().m();
    other::result(1);
    other::value<legacy::e>();
}
";
    let want = [
        ("_ZN5other9parameterEN6legacy1SE", "_ZN5other9parameterEN4acme1SE"),
        ("_ZN5other4deepEN6legacy5inner1NE", "_ZN5other4deepEN4acme5inner1NE"),
        (
            "_ZN5other6hiddenEN6legacy5inner12_GLOBAL__N_11HE",
            "_ZN5other6hiddenEN4acme5inner12_GLOBAL__N_11HE",
        ),
        ("_ZN5other5aliasEPKPKN6legacy1SE", "_ZN5other5aliasEPKPKN4acme1SE"),
        ("_ZN5other6memberEMN6legacy1SEi", "_ZN5other6memberEMN4acme1SEi"),
        ("_ZN5other6nestedEPFvN6legacy2v11IEE", "_ZN5other6nestedEPFvN4acme2v11IEE"),
        (
            "_ZN5other8argumentENS_2T1INS0_IN6legacy1SEEEEE",
            "_ZN5other8argumentENS_2T1INS0_IN4acme1SEEEEE",
        ),
        ("_ZN5other6resultIiEEN6legacy1SET_", "_ZN5other6resultIiEEN4acme1SET_"),
        ("_ZN5other5valueILN6legacy1EE0EEEvv", "_ZN5other5valueILN4acme1EE0EEEvv"),
        ("_ZN5other2T1INS0_IN6legacy1SEEEE1mEv", "_ZN5other2T1INS0_IN4acme1SEEEE1mEv"),
        ("_ZN5other2T1IN6legacy1SEE1mEv", "_ZN5other2T1IN4acme1SEE1mEv"),
    ];
    // The result type of a variable is searched for tags of the ABI, which
    // its name would have.
    touched(text, &want, &["_ZN5other5typedE"]);
}

/// A name with a part that the front end only spells, and does not say which
/// declaration it is, counts as touched; so does every name if a rule is for
/// something else than a namespace.
#[test]
fn a_name_that_is_not_known_to_be_untouched_has_its_row() {
    let text = "\
struct S { template <class U> struct inner {}; };
template <class T> int member(T, typename T::template inner<int> *) { return 1; }
int plain(int) { return 2; }
int use() { return member(S(), nullptr) + plain(1); }
";
    let function = Rule { kind: KeyKind::Function, ..rule_of(("legacy", "acme")) };
    for compiler in COMPILERS {
        for standard in STANDARDS {
            let argv = [compiler, &format!("-std={standard}")];
            let always = |touch: Rule| {
                let out = walk_for(&scratch(), text, &argv, None, Some(touch));
                let always = out.symbols.iter().filter(|s| s.always);
                let functions = always.filter(|s| s.row.role == R::Declaration);
                let mut names: Vec<_> =
                    functions.map(|s| String::from_utf8(s.row.symbol.clone()).unwrap()).collect();
                names.sort();
                names
            };
            let member = "_Z6memberI1SEiT_PNS1_5innerIiEE";
            assert_eq!(always(rule_of(("legacy", "acme"))), [member], "{compiler} {standard}");
            let all = ["_Z3usev", "_Z5plaini", member];
            assert_eq!(always(function.clone()), all, "{compiler} {standard}");
        }
    }
}

/// The assembler name of what no rule touches can be a mover's new name.
#[test]
fn a_given_name_has_its_row_in_any_case() {
    let text = "\
namespace legacy { int f(int) { return 1; } }
namespace other { int g(int) __asm__(\"_ZN4acme1fEi\"); int h(int) { return 2; } }
int use() { return other::g(1) + other::h(1) + legacy::f(1); }
";
    touched(text, &[("_ZN6legacy1fEi", "_ZN4acme1fEi")], &["_ZN4acme1fEi"]);
}

/// A dependency that already has the destination: its names can be the ones
/// that movers get, so the image has their rows.
#[test]
fn the_image_has_the_names_that_the_destination_holds() {
    let text = "namespace acme { int g(int) { return 1; } } int h(int) { return acme::g(1); }";
    for standard in STANDARDS {
        let out = walk(text, &["g++", &format!("-std={standard}")], Some(("acme", "legacy")), true);
        let always: Vec<_> = out.symbols.iter().filter(|s| s.always).collect();
        assert_eq!(always.len(), 1, "{always:?}");
        assert_eq!(always[0].row.symbol, b"_ZN4acme1gEi");
        assert_eq!((counter(&out, "rows"), counter(&out, "untouched")), (1, 1));
    }
}

/// Classes whose special members nobody declares: a plain one, one that a
/// template makes, and one with a virtual base (`mid`, `below`). `each` uses
/// all of theirs, those of `root` and `mid` through the classes above them.
const IMPLICIT: &str = "\
namespace legacy {
struct part {
    part();
    part(const part &);
    part(part &&);
    ~part();
    part &operator=(const part &);
    part &operator=(part &&);
};
struct whole { part p; };
template <class T> struct box { part p; T t; };
struct root { part p; };
struct mid : virtual root { part q; };
struct below : mid {};
}
template <class T> void each() {
    T a, b(a), c(static_cast<T &&>(b));
    a = b;
    a = static_cast<T &&>(c);
}
void use() {
    each<legacy::whole>();
    each<legacy::box<int>>();
    each<legacy::below>();
}
";

/// The names of all special members of `IMPLICIT`'s class `class`; `own` is
/// the class in its own parameters.
fn special_members(class: &str, own: &str) -> Vec<(R, String)> {
    let parameters = [format!("RK{own}"), format!("O{own}")];
    let mut names = Vec::new();
    let variants = [("1", R::CompleteStructor), ("2", R::BaseStructor), ("5", R::StructorComdat)];
    for (n, role) in variants {
        names.push((role, format!("_ZN6legacy{class}C{n}Ev")));
        names.push((role, format!("_ZN6legacy{class}D{n}Ev")));
        for p in &parameters {
            names.push((role, format!("_ZN6legacy{class}C{n}E{p}")));
        }
    }
    names.push((R::DeletingStructor, format!("_ZN6legacy{class}D0Ev")));
    for p in &parameters {
        names.push((R::Declaration, format!("_ZN6legacy{class}aSE{p}")));
    }
    names.sort();
    names
}

/// The name in the object of the same unit has a row. clang++ 19 and g++ 13
/// write no name of these classes that is not here, at each of the three
/// standards (`nm`). Of `whole`, `box<int>` and `root` clang++ writes the base
/// variants and the assignments, g++ the complete variants and the comdats
/// besides; of `mid` both write the base variants and the assignments; of
/// `below` the complete variants and the assignments, clang++ `D2` besides.
/// The other rows join nothing.
#[test]
fn a_used_implicit_special_member_has_its_names() {
    let classes = [
        ("5whole", "S0_"),
        ("3boxIiE", "S1_"),
        ("4root", "S0_"),
        ("3mid", "S0_"),
        ("5below", "S0_"),
    ];
    for compiler in COMPILERS {
        for standard in STANDARDS {
            let out = walk(IMPLICIT, &[compiler, &format!("-std={standard}")], None, true);
            assert!(
                out.symbols
                    .iter()
                    .filter(|s| s.row.symbol.starts_with(b"_ZN6legacy"))
                    .all(|s| s.always)
            );
            let rows = named(&out);
            for (class, own) in classes {
                let prefix = format!("_ZN6legacy{class}");
                let ours: Vec<_> =
                    rows.iter().filter(|(_, n)| n.starts_with(&prefix)).cloned().collect();
                let mut want = special_members(class, own);
                want.retain(|(role, _)| compiler != LISTED || is_written(*role));
                assert_eq!(ours, want, "{compiler} {standard}");
            }
        }
    }
}

/// The name in the object of the same unit has a row, also when only another
/// implicit member (`inner`) or a `delete` in a template (`held`) uses the
/// member. What the unit declares and never uses has no key and no row, and
/// no compiler writes a name for it.
#[test]
fn a_special_member_has_its_row_when_the_unit_uses_it() {
    let text = "\
namespace legacy {
struct part {
    part();
    part(const part &);
    part(part &&);
    ~part();
    part &operator=(const part &);
    part &operator=(part &&);
};
template <class T> struct counted {
    void release() const { delete static_cast<const T *>(this); }
};
struct held : counted<held> { part p; };
struct inner { part p; };
struct outer { inner i; };
}
void drop(const legacy::held *h) { h->release(); }
void copy(const legacy::outer &o) { legacy::outer c(o); c = o; }
";
    // `nm` of g++ 13 at each of the three standards. clang++ 19 writes the
    // base variants and the assignments alone.
    let written = [
        "_ZN6legacy4heldD1Ev",
        "_ZN6legacy4heldD2Ev",
        "_ZN6legacy4heldD5Ev",
        "_ZN6legacy5innerC1ERKS0_",
        "_ZN6legacy5innerC2ERKS0_",
        "_ZN6legacy5innerC5ERKS0_",
        "_ZN6legacy5innerD1Ev",
        "_ZN6legacy5innerD2Ev",
        "_ZN6legacy5innerD5Ev",
        "_ZN6legacy5inneraSERKS0_",
        "_ZN6legacy5outerC1ERKS0_",
        "_ZN6legacy5outerC2ERKS0_",
        "_ZN6legacy5outerC5ERKS0_",
        "_ZN6legacy5outerD1Ev",
        "_ZN6legacy5outerD2Ev",
        "_ZN6legacy5outerD5Ev",
        "_ZN6legacy5outeraSERKS0_",
    ];
    for compiler in COMPILERS {
        for standard in STANDARDS {
            let out = walk(text, &[compiler, &format!("-std={standard}")], None, true);
            let always: BTreeSet<_> = out
                .symbols
                .iter()
                .filter(|s| s.always)
                .map(|s| std::str::from_utf8(&s.row.symbol).unwrap())
                .collect();
            // The groups are g++'s alone.
            let group = |name: &str| name.contains("C5E") || name.contains("D5E");
            for name in written.into_iter().filter(|n| compiler != LISTED || !group(n)) {
                assert!(always.contains(name), "{name} {compiler} {standard}");
            }
            let unused = ["4heldC", "4heldaS", "5innerC1EO", "5inneraSEO", "5outerC1Ev"];
            for part in unused {
                assert!(!always.iter().any(|n| n.contains(part)), "{part} {compiler} {standard}");
            }
        }
    }
}

/// The name in the object of the same unit has a row on both sides of a
/// change of the class's name, with one key and one role.
#[test]
fn used_implicit_special_members_join_by_key_and_role() {
    let image = IMPLICIT.replace("legacy", "acme");
    for compiler in COMPILERS {
        for standard in STANDARDS {
            let argv = [compiler, &format!("-std={standard}")];
            let pre = walk(IMPLICIT, &argv, None, true);
            let post = walk(&image, &argv, Some(("acme", "legacy")), true);
            assert_eq!(pre.symbols.len(), post.symbols.len());
            let mut moved = 0;
            for (a, b) in pre.symbols.iter().zip(&post.symbols) {
                assert_eq!((a.row.key, a.row.role), (b.row.key, b.row.role));
                let name = |s: &[u8]| String::from_utf8(s.to_vec()).unwrap();
                let (a, b) = (name(&a.row.symbol), name(&b.row.symbol));
                assert_eq!(a.replace("6legacy", "4acme"), b, "{compiler} {standard}");
                moved += usize::from(a != b);
            }
            // 15 of each of the five classes, and those of `part` and `each`.
            assert!(moved > 75, "{moved}");
        }
    }
}

const TAGGED: &[&str] = &[
    "_ZN6legacy6holderIiE3getB2v2Ev",
    "_ZN6legacy6holderIiEC1Ev",
    "_ZN6legacy6holderIiEC2Ev",
    "_ZN6legacy6holderIiEC5Ev",
    "_ZTIN6legacy6holderIiEE",
    "_ZTSN6legacy6holderIiEE",
];
const LIST: &[&str] = &[
    "_ZN6legacy1DD0Ev",
    "_ZN6legacy1DD1Ev",
    "_ZN6legacy1DD2Ev",
    "_ZN6legacy1DD5Ev",
    "_ZN6legacy2ilE",
    "_ZNKSt16initializer_listIN6legacy1DEE3endEv",
    "_ZNKSt16initializer_listIN6legacy1DEE4sizeEv",
    "_ZNKSt16initializer_listIN6legacy1DEE5beginEv",
    "_ZNSt16initializer_listIN6legacy1DEEC1EPKS1_m",
    "_ZNSt16initializer_listIN6legacy1DEEC1Ev",
    "_ZNSt16initializer_listIN6legacy1DEEC2EPKS1_m",
    "_ZNSt16initializer_listIN6legacy1DEEC2Ev",
    "_ZNSt16initializer_listIN6legacy1DEEC5EPKS1_m",
    "_ZNSt16initializer_listIN6legacy1DEEC5Ev",
    "_ZTIN6legacy1DE",
    "_ZTISt16initializer_listIN6legacy1DEE",
    "_ZTSN6legacy1DE",
    "_ZTSSt16initializer_listIN6legacy1DEE",
];

/// WP-852 §3: for g++ a name of the front end's list is the only one of its
/// role, one that it knows to differ gives no row, and for any other reason the
/// proposal stays.
#[test]
fn a_name_for_gcc_is_of_the_list_or_a_proposal() {
    let tagged = "\
namespace legacy {
template <class T> struct holder { int get(); };
template <> struct holder<int> { __attribute__((abi_tag(\"v2\"))) int get(); };
int holder<int>::get() { return 1; }
}
int use() { return legacy::holder<int>().get(); }
";
    let list = "\
#include <initializer_list>
namespace legacy {
struct D { int v; ~D(); };
inline std::initializer_list<D> il = {D{1}};
}
unsigned long use() { return legacy::il.size(); }
";
    let constrained = "\
namespace legacy { struct E { int v; }; }
template <class T> requires(sizeof(T) > 1) int g(const T &) { return 7; }
int plain(const legacy::E &) { return 1; }
int use() { return g(legacy::E{}); }
";
    let of = |text: &str, standards: &[&str]| {
        let mut all = Vec::new();
        for major in [13, 14] {
            for standard in standards {
                let argv = ["g++", &format!("-std={standard}")];
                let touch = Some(rule_of(("legacy", "acme")));
                let out = walk_by(&scratch(), text, &argv, (Family::Gnu, major), None, touch);
                let kept = out.symbols.iter().filter(|s| s.always);
                let kept: BTreeSet<_> =
                    kept.map(|s| String::from_utf8(s.row.symbol.clone()).unwrap()).collect();
                let divergent = counter(&out, "reason.known_divergence");
                all.push((kept, [counter(&out, "proposed.without_row"), divergent]));
            }
        }
        all
    };
    for (text, want, unlisted) in [(tagged, TAGGED, 1), (list, LIST, 2)] {
        for (kept, counts) in of(text, &STANDARDS) {
            assert_eq!(kept.iter().map(String::as_str).collect::<Vec<_>>(), want);
            assert_eq!(counts, [unlisted, 0]);
        }
    }
    // `plain` has the name of the list. So has `g` for g++ 13, which writes no
    // condition into it. For g++ 14, which does, the name is a proposal.
    let plain = ["_Z5plainRKN6legacy1EE", "_ZTIN6legacy1EE", "_ZTSN6legacy1EE"].map(str::to_owned);
    let with = |g: &str| plain.iter().cloned().chain([g.to_owned()]).collect::<BTreeSet<_>>();
    let of_13 = (with("_Z1gIN6legacy1EEEiRKT_"), [0, 0]);
    let of_14 = (with("_Z1gIN6legacy1EEQgtstT_Li1EEiRKS2_"), [1, 0]);
    let want = [of_13.clone(), of_13, of_14.clone(), of_14];
    assert_eq!(of(constrained, &["c++20", "c++23"]), want);
}

/// `spec/landed/migrate/WP-863.md` §1: a member is of its class, that of a
/// specialisation of the template, and what has no row of what holds it. The
/// walk of the image gives the same units, by the keys of the source.
#[test]
fn the_owner_of_a_symbol_is_its_namespace_scope_unit() {
    let text = |space: &str| {
        format!(
            "namespace {space} {{
struct K {{ int a(); struct In {{ int b(); }}; }};
struct D {{ int n = 0; ~D(); }};
int K::a() {{ return 1; }}
int K::In::b() {{ return 2; }}
namespace {{ struct U {{ int c() {{ return 3; }} }}; }}
template <class T> struct P {{ int d() {{ return 4; }} }};
inline int &f() {{ static D n; return n.n; }}
inline int g() {{ struct L {{ int e() {{ return 5; }} }}; return L().e(); }}
inline auto h = [] {{ static int m = K().a(); return m; }};
inline thread_local int t = K().a();
}}
int use() {{
  static int own = 6;
  return {space}::U().c() + {space}::P<int>().d() + {space}::f() + {space}::g() + {space}::h()
    + {space}::t + own;
}}
"
        )
    };
    for standard in STANDARDS {
        let argv = [LISTED, &format!("-std={standard}")];
        // One directory: what is local to a file has the file in its key.
        let dir = scratch();
        let source = walk_in(&dir, &text("legacy"), &argv, None, true);
        let image = walk_in(&dir, &text("acme"), &argv, Some(("acme", "legacy")), true);
        let key = |out: &Output, name: &str| {
            let row = out.symbols.iter().find(|s| s.row.symbol == name.as_bytes());
            row.unwrap_or_else(|| panic!("{name}: {:?}", named(out))).row.key
        };
        // A member's own unit is no owner of it.
        let member = |out: &Output, name: &str| -> Vec<Digest> {
            out.owners.of_member(key(out, name)).collect()
        };
        let class = key(&source, "_ZTIN6legacy1KE");
        assert_eq!(member(&source, "_ZN6legacy1K1aEv"), [class]);
        assert_eq!(member(&source, "_ZN6legacy1K2In1bEv"), [class]);
        assert_eq!(member(&source, "_ZTIN6legacy1K2InE"), [class]);
        assert_eq!(member(&source, "_ZTIN6legacy1KE"), []);
        assert_eq!(member(&source, "_ZN6legacy1fEv"), []);
        // The unit of an unnamed namespace is of its file.
        let unnamed = key(&source, "_ZTIN6legacy12_GLOBAL__N_11UE");
        let [of_c] = member(&source, "_ZN6legacy12_GLOBAL__N_11U1cEv")[..] else { panic!() };
        assert_ne!(of_c, unnamed);
        // The template, not its specialisation.
        let special = key(&source, "_ZTIN6legacy1PIiEE");
        let [of_d] = member(&source, "_ZN6legacy1PIiE1dEv")[..] else { panic!() };
        assert_ne!(of_d, special);
        assert_eq!(member(&source, "_ZTIN6legacy1PIiEE"), [of_d]);

        let symbol =
            |out: &Output, name: &str| -> Vec<Digest> { out.owners.of_symbol(name).collect() };
        let function = key(&source, "_ZN6legacy1fEv");
        assert_eq!(symbol(&source, "_ZZN6legacy1fEvE1n"), [function]);
        // STATED LIMIT: the list gives these a name only in a parse that records how
        // variables start, and the digest of such a parse is not to be compared.
        assert_eq!(symbol(&source, "_ZGVZN6legacy1fEvE1n"), []);
        assert_eq!(symbol(&source, "_ZTWN6legacy1tE"), []);
        // What an initialiser holds is of the variable.
        let variable = key(&source, "_ZN6legacy1hE");
        assert_eq!(symbol(&source, "_ZZNK6legacy1hMUlvE_clEvE1m"), [variable]);
        // It has a row.
        assert_eq!(symbol(&source, "_ZN6legacy1fEv"), []);
        // No rule moves what holds it.
        assert_eq!(symbol(&source, "_ZZ3usevE3own"), []);

        assert_eq!(source.owners.members, image.owners.members, "{standard}");
        let units = |out: &Output| -> Vec<Digest> {
            let mut units: Vec<_> = out.owners.symbols.iter().map(|(_, unit)| *unit).collect();
            units.sort_unstable();
            units
        };
        assert_eq!(units(&source), units(&image), "{standard}");
        let none = walk(&text("legacy"), &argv, None, false);
        assert_eq!(none.owners, slip_model::migrate::symbols::Owners::default());
    }
}
