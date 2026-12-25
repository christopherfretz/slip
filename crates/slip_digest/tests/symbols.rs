//! The front end's symbols by the keys of the walk (`slip_digest::symbols`,
//! WP-713), at C++17, 20 and 23 and at both clang levels.

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

use std::collections::BTreeSet;

use slip_digest::map::with_input;
use slip_digest::{Detail, Options, Output, ReadOnly, digest};
use slip_kiln::{ParseOptions, parse_observer_with};
use slip_model::keys::RuleTable;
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

fn walk_in(
    dir: &std::path::Path,
    text: &str,
    argv: &[&str],
    rule: Option<(&str, &str)>,
    symbols: bool,
) -> Output {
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
    let rules = rule.map(|(from, to)| MigrateRule::parse(from, to).unwrap().to_key_rule());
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
        symbols,
        tokens: &[],
    };
    let parse = ParseOptions::default();
    let (shard, read) = parse_observer_with(&observer, Phase::Map, 0, parse, |unit| {
        with_input(unit, &<[u8]>::to_vec, |input| digest(input, &options)).unwrap()
    })
    .unwrap();
    assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
    read.unwrap()
}

fn named(output: &Output) -> Vec<(R, String)> {
    let name = |s: &[u8]| String::from_utf8(s.to_vec()).unwrap();
    let mut rows: Vec<_> = output.symbols.iter().map(|r| (r.role, name(&r.symbol))).collect();
    rows.sort();
    rows
}

fn counter(output: &Output, name: &str) -> u64 {
    let name = format!("digest.symbols.{name}");
    output.counters.iter().find(|c| c.name == name).map_or(0, |c| c.value)
}

/// Asserts the rows of `text` in every form, under any rule.
fn rows(text: &str, want: &[(R, &str)]) -> Output {
    let mut want: Vec<_> = want.iter().map(|(r, s)| (*r, (*s).to_owned())).collect();
    want.sort();
    let mut last = None;
    for compiler in COMPILERS {
        for standard in STANDARDS {
            let out = walk(text, &[compiler, &format!("-std={standard}")], None, true);
            assert_eq!(named(&out), want, "{compiler} {standard}");
            assert_eq!(counter(&out, "rows"), want.len() as u64);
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
fn a_name_that_depends_on_the_order_of_the_names_has_no_row() {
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
            assert!(!names.iter().any(|(_, n)| n.contains('$')), "{names:?}");
            // The number of a lambda in an inline function is the program's.
            assert!(holds("_ZZ4eachiENKUliE_clEi"), "{names:?}");
            assert!(!holds("_ZZ3useiE4kept"), "{names:?}");
            assert_eq!(counter(&out, "static_local"), 1);
            assert!(counter(&out, "numbered") >= 3, "{:?}", out.counters);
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
        let joins = |o: &Output| o.symbols.iter().map(|r| (r.key, r.role)).collect::<Vec<_>>();
        assert_eq!(joins(&pre), joins(&post));
        let same: Vec<_> = pre
            .symbols
            .iter()
            .zip(&post.symbols)
            .filter(|(a, b)| a.symbol == b.symbol)
            .map(|(a, _)| std::str::from_utf8(&a.symbol).unwrap())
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
    for text in [CLASSES, IMPLICIT] {
        for rule in [None, Some(("legacy", "acme")), Some(("elsewhere", "acme"))] {
            let argv = ["g++", "-std=c++23"];
            let without = walk_in(&dir, text, &argv, rule, false);
            assert!(without.symbols.is_empty());
            assert_eq!(counter(&without, "rows"), 0);
            let mut with = walk_in(&dir, text, &argv, rule, true);
            with.symbols.clear();
            with.counters.retain(|c| !c.name.starts_with("digest.symbols."));
            assert_eq!(with, without);
        }
    }
}

#[test]
fn a_unit_in_c_has_plain_names() {
    let text = "static int own; int f(void) { return own; } struct s { int a; };";
    let out = walk(text, &["clang", "-std=c17"], None, true);
    let want = [(R::Declaration, "f"), (R::Declaration, "own")];
    assert_eq!(named(&out), want.map(|(r, n)| (r, n.to_owned())));
}

/// Classes whose special members nobody declares: a plain one, one that a
/// template makes, and one with a virtual base (`mid`, `below`).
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

/// The names of the special members of `IMPLICIT`'s class `class` after
/// `_ZN6legacy`; `own` is the class in its own parameters.
fn special_members(class: &str, own: &str) -> Vec<(R, String)> {
    let mut names = Vec::new();
    let variants = [("1", R::CompleteStructor), ("2", R::BaseStructor), ("5", R::StructorComdat)];
    for (n, role) in variants {
        for parameters in ["v", &format!("RK{own}"), &format!("O{own}")] {
            names.push((role, format!("_ZN6legacy{class}C{n}E{parameters}")));
        }
        names.push((role, format!("_ZN6legacy{class}D{n}Ev")));
    }
    names.push((R::DeletingStructor, format!("_ZN6legacy{class}D0Ev")));
    for parameters in [format!("RK{own}"), format!("O{own}")] {
        names.push((R::Declaration, format!("_ZN6legacy{class}aSE{parameters}")));
    }
    names
}

/// clang++ 19 and g++ 13 write no name for these classes that is not here, at
/// each of the three standards (`nm`). For `whole`, `box<int>` and `root`
/// clang++ writes the base variants and the assignments, g++ the complete
/// variants (as aliases) and the comdats besides; for `mid` both write the
/// base variants and the assignments, for `below` the complete variants and
/// the assignments, clang++ `D2` besides. The other names join nothing.
#[test]
fn an_implicit_special_member_has_its_names() {
    for compiler in COMPILERS {
        for standard in STANDARDS {
            let out = walk(IMPLICIT, &[compiler, &format!("-std={standard}")], None, true);
            let rows = named(&out);
            for (class, own) in [
                ("5whole", "S0_"),
                ("3boxIiE", "S1_"),
                ("4root", "S0_"),
                ("3mid", "S0_"),
                ("5below", "S0_"),
            ] {
                let prefix = format!("_ZN6legacy{class}");
                let ours: Vec<_> =
                    rows.iter().filter(|(_, n)| n.starts_with(&prefix)).cloned().collect();
                let mut want = special_members(class, own);
                want.sort();
                assert_eq!(ours, want, "{compiler} {standard}");
            }
            assert_eq!(counter(&out, "unkeyed"), 0, "{:?}", out.counters);
        }
    }
}

/// Both images of a class whose name changes have the same keys and roles.
#[test]
fn implicit_special_members_join_by_key_and_role() {
    let image = IMPLICIT.replace("legacy", "acme");
    for compiler in COMPILERS {
        for standard in STANDARDS {
            let argv = [compiler, &format!("-std={standard}")];
            let pre = walk(IMPLICIT, &argv, None, true);
            let post = walk(&image, &argv, Some(("acme", "legacy")), true);
            assert_eq!(pre.symbols.len(), post.symbols.len());
            let mut moved = 0;
            for (a, b) in pre.symbols.iter().zip(&post.symbols) {
                assert_eq!((a.key, a.role), (b.key, b.role), "{compiler} {standard}");
                let name = |s: &[u8]| String::from_utf8(s.to_vec()).unwrap();
                let (a, b) = (name(&a.symbol), name(&b.symbol));
                assert_eq!(a.replace("6legacy", "4acme"), b);
                moved += usize::from(a != b);
            }
            // 15 rows for each of the five classes, and more for `part`.
            assert!(moved > 75, "{moved}");
        }
    }
}

/// A closure's conversion to a pointer and the function behind it have no
/// key. Nor has an inherited constructor: its parameters are another class's.
#[test]
fn other_implicit_members_have_no_row() {
    let text = "\
struct base { base(int); };
struct heir : base { using base::base; };
inline int (*pick())(int) { heir h(1); return [](int a) { return a; }; }
int use() { return pick()(1); }
";
    for compiler in COMPILERS {
        for standard in STANDARDS {
            let out = walk(text, &[compiler, &format!("-std={standard}")], None, true);
            let names = named(&out);
            let holds = |s: &str| names.iter().any(|(_, n)| n.contains(s));
            assert!(holds("_ZZ4pickvENKUliE_clEi"), "{names:?}");
            assert!(!holds("UliE_cv") && !holds("8__invoke") && !holds("CI"), "{names:?}");
            assert!(counter(&out, "unkeyed") >= 3, "{:?}", out.counters);
        }
    }
}
