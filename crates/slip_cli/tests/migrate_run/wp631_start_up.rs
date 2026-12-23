//! The publication gate for the start-up order of instantiated variables
//! (`spec/landed/migrate/WP-631.md`).
//!
//! In each program the move makes a call in `legacy` consider an overload of
//! `acme`, and that lookup asks for a template. The values in the comments
//! are the exits before and after the move, of g++ 14.2 and clang 19.1 at
//! C++17, C++20 and C++23.

use super::*;

#[path = "wp631_candidates.rs"]
mod candidates;
#[path = "wp631_compiler_starts.rs"]
mod compiler_starts;
#[path = "wp631_constants.rs"]
mod constants;
#[path = "wp631_engine.rs"]
mod engine;
#[path = "wp631_kept_answer.rs"]
mod kept_answer;
#[path = "wp631_known_wrong.rs"]
mod known_wrong;
#[path = "wp631_later_constants.rs"]
mod later_constants;
#[path = "wp631_refused_right.rs"]
mod refused_right;
#[path = "wp631_report.rs"]
mod report;

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
const LADDERS: &[&str] = &["--site-ladders", "--judge-rounds", "10"];

/// `dep/d.h`, which is read-only, and the owned files. Each `.cpp` is a unit.
#[derive(Clone, Copy)]
struct Program {
    header: &'static str,
    units: &'static [(&'static str, &'static str)],
}

struct Ran {
    root: case_scratch::Scratch,
    summary: Value,
    stdout: String,
    stderr: String,
}

/// A new root with the files of `program`.
fn written(tag: &str, program: Program, standard: &str) -> case_scratch::Scratch {
    let root = test_root(&format!("wp631-{tag}-{standard}"));
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    fs::write(src.join("dep/d.h"), program.header).unwrap();
    for (name, text) in program.units {
        fs::write(src.join(name), text).unwrap();
    }
    root
}

impl Ran {
    fn new(tag: &str, program: Program, standard: &str, options: &[&str]) -> Ran {
        Ran::again(written(tag, program, standard), program, standard, options)
    }

    /// Runs on the tree and the store of an earlier run.
    fn again(
        root: case_scratch::Scratch,
        program: Program,
        standard: &str,
        options: &[&str],
    ) -> Ran {
        Ran::to("acme", root, program, &[standard], options)
    }

    /// Moves `legacy` to `to`. `standard` can have more arguments of the
    /// compiler after it.
    fn to(
        to: &str,
        root: case_scratch::Scratch,
        program: Program,
        standard: &[&str],
        options: &[&str],
    ) -> Ran {
        let src = root.join("src");
        let names: Vec<&str> = program
            .units
            .iter()
            .map(|(name, _)| *name)
            .filter(|n| Path::new(n).extension().is_some_and(|e| e == "cpp"))
            .collect();
        let cdb = write_cdb_standard(
            &src,
            oracle::oracle().as_command_word(),
            &names,
            &standard.join("\", \""),
        );
        let mut args = os(&["migrate", "run", "-j", "1", "--from", "legacy", "--to", to]);
        for (flag, path) in [
            ("--db", cdb),
            ("--owned", src.clone()),
            ("--readonly", src.join("dep")),
            ("--store", root.join("store")),
            ("--summary", root.join("summary.json")),
            ("--patch", root.join("final.patch")),
        ] {
            args.push(flag.into());
            args.push(path.into_os_string());
        }
        args.extend(options.iter().map(|o| o.replace("SRC", src.to_str().unwrap()).into()));
        let (rc, stdout, stderr) = run_slip_env(&args, Some("1"));
        assert_eq!(rc, 0, "{stdout}{stderr}");
        let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
        Ran { root, summary, stdout, stderr }
    }

    fn gate(&self) -> &Value {
        get_field(&self.summary, "startup_order").unwrap()
    }

    fn state(&self) -> &str {
        get_str(self.gate(), "state").unwrap()
    }

    /// The rows as `unit: why`.
    fn findings(&self) -> Vec<String> {
        let Some(Value::Array(rows)) = get_field(self.gate(), "units") else { panic!() };
        rows.iter()
            .map(|r| {
                let main = get_str(r, "main").unwrap().rsplit('/').next().unwrap();
                format!("{main}: {}", get_str(r, "why").unwrap())
            })
            .collect()
    }

    fn row(&self, i: usize) -> &Value {
        let Some(Value::Array(rows)) = get_field(self.gate(), "units") else { panic!() };
        &rows[i]
    }

    fn patch(&self) -> String {
        fs::read_to_string(self.root.join("final.patch")).unwrap()
    }

    #[track_caller]
    fn assert_refused(&self, findings: &[&str]) {
        assert_eq!(self.state(), "refused", "{}{}", self.stdout, self.stderr);
        assert_eq!(self.findings(), findings, "{}", self.stderr);
        assert_eq!(get_str(&self.summary, "stop_reason"), Some("startup_order_unproven"));
        assert_eq!(get_field(&self.summary, "overlay"), Some(&Value::Null));
        assert_eq!(get_field(&self.summary, "changed_files"), Some(&Value::Array(vec![])));
        assert_eq!(self.patch(), "", "nothing is published");
        assert!(self.stderr.contains("startup_order_unproven"), "{}", self.stderr);
    }

    #[track_caller]
    fn assert_published(&self, state: &str) {
        assert_eq!(self.state(), state, "{}{}", self.stdout, self.stderr);
        assert_ne!(self.patch(), "", "the move is published: {}{}", self.stdout, self.stderr);
        assert!(!self.stderr.contains("startup_order_unproven"), "{}", self.stderr);
    }
}

macro_rules! next {
    ($rest:literal) => {
        concat!("inline int n=0; inline int next(){return ++n;}\n", member!("next()"), $rest)
    };
}
macro_rules! member {
    ($init:literal) => {
        concat!(
            "template<class T> struct X{ static const int m; };\n",
            "template<class T> const int X<T>::m=",
            $init,
            ";\n",
            hit!()
        )
    };
}
macro_rules! hit {
    () => {
        "template<class T> auto af(){ return X<T>::m; }
template<class T> struct C{ decltype(af<T>()) k; };
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
"
    };
}
use {hit, member, next};
const CLASS: &str = next!("namespace legacy{ } namespace acme{ int hit(const B&,C<int>); }\n");

const PROBE: &str = next!(
    "template<class T> decltype(typename T::nope(),hit(T(),0)) probe(T);
inline int probe(const B&){return 0;}
namespace legacy{ } namespace acme{ int hit(const B&,C<int>); }
"
);

/// `X<int>::m` is asked for by the lookup, and before `X<long>::m` only after
/// the move. g++ 30 -> 39, clang 57 -> 54.
const CLASS_ASKED: Program = Program {
    header: CLASS,
    units: &[(
        "m.cpp",
        r#"#include "dep/d.h"
namespace legacy{ struct E:B{}; }
int x=hit(legacy::E{},0);
int a=next();
int q=X<long>::m;
int z=sizeof(C<int>);
int main(){ return a*16+X<int>::m*4+X<long>::m; }
"#,
    )],
};

/// g++ 30 -> 27, clang 30 -> 30: g++ starts every `thread_local` variable of
/// the unit at the first use of one, in the order it defined them.
const THREAD_LOCAL: Program = Program {
    header: "inline int n=0; inline int next(){return ++n;}
template<class T> struct X{ static thread_local int m; };
template<class T> thread_local int X<T>::m=next();
template<class T> auto af(){ return X<T>::m; }
template<class T> struct C{ decltype(af<T>()) k; };
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
namespace legacy{ } namespace acme{ int hit(const B&,C<int>); }
",
    units: &[(
        "m.cpp",
        r#"#include "dep/d.h"
namespace legacy{ struct E:B{}; }
int x=hit(legacy::E{},0);
int a=next();
inline int z(){ return X<long>::m+sizeof(C<int>); }
int main(){ int l=X<long>::m, i=X<int>::m; return a*16+i*4+l; }
"#,
    )],
};

/// The variables are constant-initialized, and only their destructors run.
/// g++ 30 -> 57, clang 39 -> 45.
const DESTRUCTOR: Program = Program {
    header: r#"extern "C" [[noreturn]] void _Exit(int);
inline int s=0; struct R{ int v; constexpr R(int i):v(i){} ~R(){ s=s*4+v; } };
struct Z{ ~Z(){ _Exit(s); } }; __attribute__((init_priority(101))) Z z0;
template<class T> struct X{ static R m; }; template<class T> R X<T>::m(sizeof(T)==4?1:3);
template<class T> auto af(){ return &X<T>::m; }
template<class T> struct C{ decltype(af<T>()) k; };
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
namespace legacy{ } namespace acme{ int hit(const B&,C<int>); }
"#,
    units: &[(
        "m.cpp",
        r#"#include "dep/d.h"
namespace legacy{ struct E:B{}; }
int x=hit(legacy::E{},0);
R a(2);
R* q=&X<long>::m;
int z=sizeof(C<int>);
int main(){}
"#,
    )],
};

const ORDER: &[&str] = &["m.cpp: order_sensitive"];

/// `X<int>::s` reads `t`, which is not instantiated. g++ fills `t` at run time,
/// before `X<int>::s` or after it. Kiln and clang call `t` constant. The
/// first asks the library for a length; the others overflow to infinity.
macro_rules! reads {
    ($what:literal, $t:literal, $read:literal) => {
        Program {
            header: concat!(
                $what,
                "int rd(); template<class T> struct X{ static const int s; static constexpr const int& m=s; };
template<class T> const int X<T>::s=rd();
",
                hit!(),
                "namespace legacy{ } namespace acme{ int hit(const B&,C<int>); }\n"
            ),
            units: &[(
                "m.cpp",
                concat!(
                    "#include \"dep/d.h\"
namespace legacy{ struct E:B{}; } using H=decltype(hit(legacy::E{},0));
",
                    $t,
                    "\nint z=sizeof(C<int>);\nint rd(){ return ",
                    $read,
                    "; }\nint main(){ return X<int>::m; }\n"
                ),
            )],
        }
    };
}
const ONLY_GCC: &[(&str, Program)] = &[
    (
        "length",
        reads!(
            "#include <string>
struct Ref{ const char* p; unsigned long n;
  constexpr Ref(const char* s):p(s),n(s?std::char_traits<char>::length(s):0){} };
",
            "extern const Ref t[2]; const Ref t[2]={\"a\",\"abc\"};",
            "int(t[1].n)"
        ),
    ),
    (
        "overflow",
        reads!(
            "constexpr int big(double d){ return d*1e308*10>1?3:4; }\n",
            "extern const int t; const int t=big(1);",
            "t"
        ),
    ),
    (
        "overflow-unnamed",
        reads!(
            "constexpr int big(double d){ return d*1e308*10>1?3:4; }\n",
            "namespace{ const int t=big(1); }",
            "t"
        ),
    ),
];

/// KNOWN WRONG: published although g++ 13.3 and 14.2 change 3 -> 0, at C++17,
/// C++20 and C++23, at -O0 and -O2 (clang 19.1 3 -> 3). WP-668 owns it.
#[test]
fn an_ordinary_variable_that_only_gcc_starts_is_missed() {
    for standard in STANDARDS {
        for (tag, program) in ONLY_GCC {
            Ran::new(tag, *program, standard, &[]).assert_published("none");
        }
    }
}

/// KNOWN WRONG: published although g++ 13.3 and 14.2 change 3 -> 33, at C++17,
/// C++20 and C++23, at -O0 and -O2 (clang 19.1 33 -> 33). An initializer in
/// the class has to be a constant expression, but g++ takes one that it cannot
/// evaluate, and gives `X<int>::m` its value at run time. The standard
/// library has such members in nearly every header. WP-668 is to tell them
/// apart. This test then fails, and the program is to be refused.
#[test]
fn an_in_class_constant_that_gcc_evaluates_at_run_time_is_missed() {
    const IN_CLASS: Program = Program {
        header: "constexpr int big(double d){ return d*1e308*10>1?3:4; }
template<class T> struct X{ static const int m=big(sizeof(T)); };
template<class T> const int X<T>::m;
template<class T> auto af(){ return &X<T>::m; }
template<class T> struct C{ decltype(af<T>()) k; };
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
namespace legacy{ } namespace acme{ int hit(const B&,C<int>); }
",
        units: &[(
            "m.cpp",
            r#"#include "dep/d.h"
namespace legacy{ struct E:B{}; } using H=decltype(hit(legacy::E{},0));
int rd(); int a=rd();
int z=sizeof(C<int>);
int rd(){ return *&X<int>::m; }
int main(){ return a*10+X<int>::m; }
"#,
        )],
    };
    for standard in STANDARDS {
        for (mode, options) in [("", &[][..]), ("-ladders", LADDERS)] {
            let ran = Ran::new(&format!("in-class{mode}"), IN_CLASS, standard, options);
            ran.assert_published("none");
            assert_eq!(ran.findings(), [""; 0]);
        }
    }
}

/// Kiln and clang find the destruction of `a` and of `X<int>::m` constant.
/// g++ registers both: g++ 13.3 and 14.2 change 6 -> 9, at -O0 and -O2, clang
/// 19.1 0 -> 0. C++17 has no `constexpr` destructor.
#[test]
fn a_constant_destruction_that_gcc_registers_is_a_start() {
    const CONSTANT_DESTRUCTOR: Program = Program {
        header: r#"extern "C" [[noreturn]] void _Exit(int);
inline int s=0; struct R{ int v; constexpr R(int i):v(i){}
  constexpr ~R(){ if(!__builtin_is_constant_evaluated()) s=s*4+v; } };
struct Z{ ~Z(){ _Exit(s); } }; __attribute__((init_priority(101))) Z z0;
template<class T> struct X{ static R m; }; template<class T> R X<T>::m(1);
template<class T> auto af(){ return &X<T>::m; }
template<class T> struct C{ decltype(af<T>()) k; };
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
namespace legacy{ } namespace acme{ int hit(const B&,C<int>); }
"#,
        units: &[(
            "m.cpp",
            r#"#include "dep/d.h"
namespace legacy{ struct E:B{}; }
int x=hit(legacy::E{},0);
R a(2);
int z=sizeof(C<int>);
int main(){}
"#,
        )],
    };
    for standard in ["c++20", "c++23"] {
        for (mode, options) in [("", &[][..]), ("-ladders", LADDERS)] {
            let ran =
                Ran::new(&format!("constant-dtor{mode}"), CONSTANT_DESTRUCTOR, standard, options);
            ran.assert_refused(ORDER);
            assert_eq!(get_u64(ran.row(0), "ordinary"), Some(3), "x, a and z0");
        }
    }
}

/// Two images of the same unit can have the same variables, asked for in
/// another order. The gate asks only whether the order can matter.
#[test]
fn a_unit_whose_start_up_order_can_change_is_not_published() {
    for (tag, program) in
        [("class", CLASS_ASKED), ("thread", THREAD_LOCAL), ("destructor", DESTRUCTOR)]
    {
        for standard in STANDARDS {
            for (mode, options) in [("", &[][..]), ("-ladders", LADDERS)] {
                let ran = Ran::new(&format!("{tag}{mode}"), program, standard, options);
                ran.assert_refused(ORDER);
                assert_eq!(get_str(&ran.summary, "plan_state"), Some("incomplete"));
            }
        }
    }
}

#[test]
fn the_finding_names_the_variables_and_the_option_that_accepts_it() {
    let ran = Ran::new("names", CLASS_ASKED, "c++23", &[]);
    let row = ran.row(0);
    assert_eq!(strs(row, "variables"), ["X<int>::m", "X<long>::m"]);
    assert_eq!(get_u64(row, "ordinary"), Some(3), "x, a and q");
    assert_eq!(get_field(row, "accepted_by"), Some(&Value::Null));
    assert_eq!(get_field(row, "only_undeclared"), Some(&Value::Bool(false)));
    assert_eq!(get_field(row, "only_functions"), Some(&Value::Bool(false)));
    let main = ran.root.join("src/m.cpp");
    let line = format!("--allow-startup-order {}\n", main.display());
    assert!(ran.stderr.contains(&line), "{}", ran.stderr);
    assert!(ran.stdout.contains("startup_order 1 unproven 0 accepted"), "{}", ran.stdout);
}

/// By unit, by a directory above it, and for the whole run.
#[test]
fn an_accepted_unit_is_published_and_reported() {
    for (tag, path) in [("file", "SRC/m.cpp"), ("directory", "SRC"), ("run", "/")] {
        for (mode, options) in [("", &[][..]), ("-ladders", LADDERS)] {
            let options = [options, &["--allow-startup-order", path]].concat();
            let ran = Ran::new(&format!("accept-{tag}{mode}"), CLASS_ASKED, "c++20", &options);
            ran.assert_published("accepted");
            assert_eq!(ran.findings(), ORDER);
            let by = path.replace("SRC", ran.root.join("src").to_str().unwrap());
            assert_eq!(get_str(ran.row(0), "accepted_by"), Some(by.as_str()));
            assert_eq!(strs(ran.gate(), "unused"), [""; 0]);
            let line = format!("start-up order accepted by --allow-startup-order {by}: ");
            assert!(ran.stdout.contains(&line), "{}", ran.stdout);
            assert!(ran.stdout.contains("startup_order 0 unproven 1 accepted"), "{}", ran.stdout);
        }
    }
}

/// An acceptance is for the units it names. One that names no unit with the
/// finding is reported and changes nothing.
#[test]
fn an_acceptance_covers_only_the_units_it_names() {
    const TWO: Program = Program {
        header: CLASS,
        units: &[
            CLASS_ASKED.units[0],
            (
                "u.cpp",
                r#"#include "dep/d.h"
namespace legacy{ struct F:B{}; }
int u=hit(legacy::F{},0);
int v=X<long>::m;
"#,
            ),
        ],
    };
    let ran = Ran::new("one-of-two", TWO, "c++20", &["--allow-startup-order", "SRC/m.cpp"]);
    ran.assert_refused(&["m.cpp: order_sensitive", "u.cpp: order_sensitive"]);
    assert!(ran.stderr.contains("of 1 unit(s)"), "{}", ran.stderr);
    assert!(!ran.stderr.contains("m.cpp"), "{}", ran.stderr);
    assert!(get_str(ran.row(0), "accepted_by").is_some());

    let ran = Ran::new("unused", ORDINARY, "c++20", &["--allow-startup-order", "SRC/m.cpp"]);
    ran.assert_published("none");
    assert_eq!(strs(ran.gate(), "unused").len(), 1);
    assert!(ran.stdout.contains("unused --allow-startup-order "), "{}", ran.stdout);
}

#[test]
fn an_acceptance_of_a_path_that_does_not_exist_is_an_input_error() {
    let root = test_root("wp631-no-path");
    fs::create_dir_all(root.join("src")).unwrap();
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme"]);
    for (flag, path) in
        [("--db", "db.json"), ("--owned", "src"), ("--allow-startup-order", "src/no.cpp")]
    {
        args.push(flag.into());
        args.push(root.join(path).into_os_string());
    }
    let (rc, _, stderr) = run_slip_env(&args, Some("1"));
    assert_eq!(rc, 3, "{stderr}");
    assert!(stderr.contains("src/no.cpp"), "{stderr}");
}

/// The answer for the pre-image outlives the run, and a damaged one is read
/// again from the source.
#[test]
fn the_pre_image_is_parsed_once_for_all_runs() {
    let entries = |ran: &Ran| {
        let mut out: Vec<(PathBuf, Vec<u8>, std::time::SystemTime)> =
            fs::read_dir(ran.root.join("store/start-up"))
                .unwrap()
                .map(|e| e.unwrap().path())
                .map(|p| {
                    let written = fs::metadata(&p).unwrap().modified().unwrap();
                    (p.clone(), fs::read(&p).unwrap(), written)
                })
                .collect();
        out.sort();
        out
    };
    let first = Ran::new("store", CLASS_ASKED, "c++20", &[]);
    first.assert_refused(ORDER);
    let kept = entries(&first);
    assert_eq!(kept.len(), 1);

    let second = Ran::again(first.root, CLASS_ASKED, "c++20", &[]);
    second.assert_refused(ORDER);
    assert_eq!(entries(&second), kept, "read, not written");

    fs::write(&kept[0].0, b"damaged").unwrap();
    let third = Ran::again(second.root, CLASS_ASKED, "c++20", &[]);
    third.assert_refused(ORDER);
    assert_eq!(entries(&third)[0].1, kept[0].1, "written again");

    // Another pre-image has another answer.
    let header = third.root.join("src/dep/d.h");
    fs::write(&header, CLASS.replace("const int X<T>::m=next()", "constexpr int X<T>::m=3"))
        .unwrap();
    let fourth = Ran::again(third.root, CLASS_ASKED, "c++20", &[]);
    fourth.assert_published("none");
    assert_eq!(entries(&fourth).len(), 2);
}

/// Nothing here is instantiated.
const ORDINARY: Program = Program {
    header: "inline int n=0; inline int next(){return ++n;}
namespace legacy{ } namespace acme{ }
",
    units: &[(
        "m.cpp",
        r#"#include "dep/d.h"
namespace legacy{ struct E{}; int a=next(); int b=next(); }
int main(){ return legacy::a*4+legacy::b; }
"#,
    )],
};

/// `X<int>::m` starts alone: there is no order.
const ALONE: Program = Program {
    header: CLASS,
    units: &[(
        "m.cpp",
        r#"#include "dep/d.h"
namespace legacy{ struct E:B{}; inline int f(){ return X<int>::m; } }
int main(){ return legacy::f(); }
"#,
    )],
};

/// Many instantiated variables, all declared constants.
const CONSTANT: Program = Program {
    header: concat!(
        "template<class T> struct X{ static constexpr int m=3; };\n",
        hit!(),
        "namespace legacy{ } namespace acme{ int hit(const B&,C<int>); }\n"
    ),
    units: &[(
        "m.cpp",
        r#"#include "dep/d.h"
namespace legacy{ struct E:B{}; }
int one(){ return 1; }
int x=hit(legacy::E{},0);
int a=one();
int main(){ return a+X<int>::m+X<long>::m; }
"#,
    )],
};

/// What the edits do not reach is the same program before and after.
const NOT_REACHED: Program = Program {
    header: CLASS,
    units: &[
        (
            "m.cpp",
            r#"#include "dep/d.h"
int a=next();
int q=X<long>::m;
int main(){ return a*4+X<int>::m; }
"#,
        ),
        ("u.cpp", "namespace legacy{ struct E{}; }\nlegacy::E e;\n"),
    ],
};

#[test]
fn a_unit_whose_start_up_order_cannot_change_is_published() {
    for (tag, program, parsed) in [
        ("ordinary", ORDINARY, 1),
        ("alone", ALONE, 1),
        ("constant", CONSTANT, 1),
        ("not-reached", NOT_REACHED, 1),
    ] {
        for standard in STANDARDS {
            for (mode, options) in [("", &[][..]), ("-ladders", LADDERS)] {
                let ran = Ran::new(&format!("{tag}{mode}"), program, standard, options);
                ran.assert_published("none");
                assert_eq!(ran.findings(), [""; 0], "{tag}");
                assert_eq!(get_u64(ran.gate(), "parsed"), Some(parsed), "{tag}");
            }
        }
    }
}

/// `u.cpp` starts nothing but `X<int>::m`, and only after the move.
const ONLY: Program = Program {
    header: CLASS,
    units: &[
        (
            "m.cpp",
            r#"#include "dep/d.h"
int a=next();
inline int y(){ return X<int>::m; }
int main(){ return a*4+X<int>::m; }
"#,
        ),
        (
            "u.cpp",
            r#"#include "dep/d.h"
namespace legacy{ struct E:B{}; }
using U=decltype(hit(legacy::E{},0));
"#,
        ),
    ],
};

/// The copy of `u.cpp` ([`ONLY`]) is started before `a` of `m.cpp` when `u.cpp`
/// is linked first: g++ 6 -> 9, clang 9 -> 9.
#[test]
fn a_unit_that_begins_to_start_an_instantiated_variable_is_not_published() {
    for standard in STANDARDS {
        let ran = Ran::new("one-image", ONLY, standard, &[]);
        ran.assert_refused(&["u.cpp: one_image_only"]);
        assert_eq!(strs(ran.row(0), "variables"), ["X<int>::m"]);
        assert_eq!(get_u64(ran.row(0), "ordinary"), Some(0));
    }
}

/// KNOWN WRONG: published although g++ 6 -> 9 (clang 9 -> 9) with `u.cpp`
/// linked first, at C++17, C++20 and C++23. As above, but the lookup is in a
/// candidate that has failed already. g++ goes on and defines `X<int>::m` in
/// `u.cpp`; Kiln, as clang, stops there, so the unit starts nothing in either
/// image. The limit is a variable that only a compiler instantiates
/// (`spec/landed/migrate/WP-631.md`). WP-695 owns it.
#[test]
fn units_begin_hidden() {
    const HIDDEN: Program = Program {
        header: PROBE,
        units: &[
            (
                "m.cpp",
                r#"#include "dep/d.h"
int a=next();
inline int y(){ return X<int>::m; }
int main(){ return a*4+X<int>::m; }
"#,
            ),
            (
                "u.cpp",
                r#"#include "dep/d.h"
namespace legacy{ struct E:B{}; }
using U=decltype(probe(legacy::E{}));
"#,
            ),
        ],
    };
    for standard in STANDARDS {
        for (mode, options) in [("", &[][..]), ("-ladders", LADDERS)] {
            let ran = Ran::new(&format!("hidden{mode}"), HIDDEN, standard, options);
            ran.assert_published("none");
        }
    }
}

/// KNOWN WRONG: published although g++ 12 -> 23 (clang 12 -> 12), at C++17,
/// C++20 and C++23. As above, in one unit, where two ordinary variables start.
/// Kiln sees no instantiated variable that starts there, so the unit has no
/// finding.
#[test]
fn a_unit_with_ordinary_starts_begins_hidden() {
    const HIDDEN: Program = Program {
        header: PROBE,
        units: &[(
            "m.cpp",
            r#"#include "dep/d.h"
namespace legacy{ struct E:B{}; } using U1=decltype(probe(legacy::E{}));
int a=next(); int b=next();
int main(){ return a*10+b; }
"#,
        )],
    };
    for standard in STANDARDS {
        for (mode, options) in [("", &[][..]), ("-ladders", LADDERS)] {
            let ran = Ran::new(&format!("hidden-one{mode}"), HIDDEN, standard, options);
            ran.assert_published("none");
            assert_eq!(ran.findings(), [""; 0]);
        }
    }
}

macro_rules! declared_first {
    ($g:literal) => {
        Program {
            header: CLASS,
            units: &[(
                "m.cpp",
                concat!(
                    "#include \"dep/d.h\"
namespace legacy{ struct E:B{}; } using H=decltype(hit(legacy::E{},0));
",
                    $g,
                    "\nint z=sizeof(C<int>);\nint main(){ return g()*10+X<int>::m; }\n"
                ),
            )],
        }
    };
}

/// An `extern` declaration in a function comes before the definition of `a`,
/// which starts before `X<int>::m` only in one image. Each form changes 12 ->
/// 21 with g++ 13.3 and 14.2, at -O0 and -O2; clang 19.1 gives 21 -> 21.
#[test]
fn a_variable_that_a_function_declares_first_is_a_start() {
    for (tag, program) in [
        ("function", declared_first!("int g(){ extern int a; return a; }\nint a=next();")),
        (
            "lambda",
            declared_first!("int g(){ return []{ extern int a; return a; }(); }\nint a=next();"),
        ),
        (
            "block",
            declared_first!(
                "int g(){ if(true){ extern int a; return a; } return 0; }\nint a=next();"
            ),
        ),
        (
            "namespace",
            declared_first!(
                "namespace p{ int g(){ extern int a; return a; }\nint a=next(); } using p::g;"
            ),
        ),
    ] {
        for standard in STANDARDS {
            for (mode, options) in [("", &[][..]), ("-ladders", LADDERS)] {
                let ran = Ran::new(&format!("declared-{tag}{mode}"), program, standard, options);
                ran.assert_refused(ORDER);
                assert_eq!(strs(ran.row(0), "variables"), ["X<int>::m"], "{tag}");
                assert_eq!(get_u64(ran.row(0), "ordinary"), Some(1), "{tag}");
            }
        }
    }
}

macro_rules! runs_by_itself {
    ($function:literal, $t:literal, $int:literal, $long:literal) => {
        Program {
            header: concat!(
                "template <class T, class U> struct dep_s { using type = U; };
template <class T, class U> using dep_t = typename dep_s<T, U>::type;
inline int n = 7;
",
                $function,
                "\ntemplate <class T> auto touch() { return &",
                $t,
                "; }
template <class T> struct K { char c[sizeof(touch<dep_t<T, long>>())]; };
struct B { };
constexpr int hit(const B&) { return 1; }
namespace legacy { }
namespace acme { constexpr int hit(const K<int>&) { return 1; } }
"
            ),
            units: &[(
                "m.cpp",
                concat!(
                    "#include \"dep/d.h\"
namespace legacy { struct E : B { int v; }; }
int x = hit(legacy::E{}) * 0;
void (*pa)() = &",
                    $int,
                    "; void (*pb)() = &",
                    $long,
                    "; int zz = sizeof(K<int>);\nint main() { return n; }\n"
                ),
            )],
        }
    };
}

/// Two specializations of a function that runs before `main`, or after it, are
/// defined in another order after the move. g++ 13.3 and 14.2 and clang 19.1
/// change 7 -> 50 at -O0 and -O2.
#[test]
fn a_function_that_runs_at_start_up_or_exit_is_a_start() {
    for (tag, program, names) in [
        (
            "constructor",
            runs_by_itself!(
                "template <class T> __attribute__((constructor)) void reg() { n = sizeof(T) == 4 ? 50 : 7; }",
                "reg<T>",
                "reg<int>",
                "reg<long>"
            ),
            ["reg<int>()", "reg<long>()"],
        ),
        (
            "destructor",
            runs_by_itself!(
                "extern \"C\" [[noreturn]] void _Exit(int);
template <class T> __attribute__((destructor)) void reg() { _Exit(sizeof(T) == 4 ? 50 : 7); }",
                "reg<T>",
                "reg<int>",
                "reg<long>"
            ),
            ["reg<int>()", "reg<long>()"],
        ),
    ] {
        for standard in STANDARDS {
            for (mode, options) in [("", &[][..]), ("-ladders", LADDERS)] {
                let ran = Ran::new(&format!("{tag}{mode}"), program, standard, options);
                ran.assert_refused(ORDER);
                assert_eq!(strs(ran.row(0), "variables"), names, "{tag}");
                assert_eq!(get_field(ran.row(0), "only_functions"), Some(&Value::Bool(true)));
                assert_eq!(get_field(ran.row(0), "only_undeclared"), Some(&Value::Bool(false)));
                let why = "a function is declared `constructor` or `destructor`";
                assert!(ran.stderr.contains(why), "{}", ran.stderr);
            }
        }
    }
}

/// KNOWN WRONG: published although clang 19.1 changes 7 -> 50, at C++17, C++20
/// and C++23, at -O0 and -O2. Only the definition of the member outside the
/// class has the attribute. clang gives it to the instantiated function and
/// runs that. The front end does not record it there. g++ 13.3 and 14.2 do not
/// run the function: 7 -> 7. Owned by Kiln WP-4505: when a pin has the
/// attribute, this test fails, and the program is to be refused.
#[test]
fn a_member_that_only_its_definition_marks_to_run_is_missed() {
    let program = runs_by_itself!(
        "template <class T> struct R { static void reg(); };
template <class T> __attribute__((constructor)) void R<T>::reg() { n = sizeof(T) == 4 ? 50 : 7; }",
        "R<T>::reg",
        "R<int>::reg",
        "R<long>::reg"
    );
    for standard in STANDARDS {
        for (mode, options) in [("-engine", engine::ENGINE), ("", &[]), ("-ladders", LADDERS)] {
            let ran = Ran::new(&format!("member{mode}"), program, standard, options);
            ran.assert_published("none");
            assert_eq!(ran.findings(), [""; 0]);
        }
    }
}

macro_rules! late {
    ($before:literal, $constness:literal) => {
        concat!(
            $before,
            "int f(long);
template<class T> struct X{ static ",
            $constness,
            " int m; }; template<class T> ",
            $constness,
            " int X<T>::m=f(T());
template<class T> auto af(){ return X<T>::m; }
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
namespace legacy{ } namespace acme{
template<class T> int hit(const B&,T,char(*)[sizeof(af<T>())]=0); }
"
        )
    };
}
macro_rules! late_unit {
    ($after:literal) => {
        &[(
            "m.cpp",
            concat!(
                r#"#include "dep/d.h"
namespace legacy{ struct E:B{}; }
int x=sizeof(hit(legacy::E{},0));
int z=sizeof(af<long>())+sizeof(af<int>());
"#,
                $after,
                "int f(long){ return X<int>::m; }
int main(){ return X<long>::m*10+X<int>::m; }
"
            ),
        )]
    };
}
/// `X<int>::m` starts with a constexpr function that is defined after its
/// use, and `X<long>::m` reads it. Nothing else starts. g++ 5 -> 55, clang
/// 5 -> 55. Kiln calls `X<int>::m` early-static, which binds no compiler, so
/// it starts here.
#[test]
fn a_value_that_a_compiler_may_give_early_is_a_start() {
    let late = Program {
        header: late!("constexpr int f(int); ", "const"),
        units: late_unit!("constexpr int f(int){ return 5; }\n"),
    };
    // Defined before the use, with the same exits in both images: 55 -> 55.
    // The members are declared `const` only, so this one is refused without
    // need.
    let defined = Program {
        header: late!("constexpr int f(int){ return 5; } ", "const"),
        units: late_unit!(""),
    };
    for standard in STANDARDS {
        Ran::new("early", late, standard, &[]).assert_refused(ORDER);
        Ran::new("early-twin", defined, standard, &[]).assert_refused(ORDER);
    }
}

/// g++ 5 -> 55, at C++17, C++20 and C++23 (clang 55 -> 55). As above without
/// `const`. clang makes `X<int>::m` constant, because it instantiates the
/// member at the end of the unit, where `f` is defined. g++ does not. Kiln's
/// fact is constant, which proves nothing, as the member is not declared
/// `constexpr` or `constinit`.
#[test]
fn a_member_that_is_constant_only_by_its_place_is_not_published() {
    let late = Program {
        header: late!("constexpr int f(int); ", ""),
        units: late_unit!("constexpr int f(int){ return 5; }\n"),
    };
    for standard in STANDARDS {
        let ran = Ran::new("by-place", late, standard, &[]);
        ran.assert_refused(ORDER);
        assert_eq!(get_field(ran.row(0), "only_undeclared"), Some(&Value::Bool(true)));
        assert!(ran.stderr.contains("where none is declared `constexpr`"), "{}", ran.stderr);
    }
}

/// A function template whose value is that of a variable in it. The value
/// asks whether it is a constant. The lookup asks for `sl<int>` before `f` is
/// defined, but only after the move.
macro_rules! local {
    ($before:literal, $sl:literal) => {
        concat!(
            $before,
            $sl,
            "
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
namespace legacy{ } namespace acme{
template<class T> int hit(const B&,T,char(*)[sizeof(sl<T>())]=0); }
"
        )
    };
}
macro_rules! local_unit {
    ($after:literal) => {
        &[(
            "m.cpp",
            concat!(
                r#"#include "dep/d.h"
namespace legacy{ struct E:B{}; }
int x=sizeof(hit(legacy::E{},0));
"#,
                $after,
                "int main(){ return sl<int>(); }
"
            ),
        )]
    };
}
const LATE: &[(&str, &str)] =
    local_unit!("constexpr int f(int){ return __builtin_is_constant_evaluated()?30:55; }\n");

/// g++ 30 -> 55, clang 30 -> 55, at C++17, C++20 and C++23. The function runs
/// in both images, so nothing about an order is in question. Kiln's fact is
/// constant before the move and early-static after it.
///
/// Verify sees this change too: the definition of `sl<int>` is another one at
/// `f(T())` (`derived_changed`), so the unit is a mismatch. With ladders a run
/// publishes only an image of which every reader is accepted (WP-571). It
/// stops before the gate, which is then not asked. Without ladders only the
/// gate withholds the image.
#[test]
fn a_variable_of_a_function_that_is_no_longer_constant_is_not_published() {
    let form = Program {
        header: local!(
            "constexpr int f(int); ",
            "template<class T> auto sl(){ static const int v=f(T()); return v; }"
        ),
        units: LATE,
    };
    let defined = Program {
        header: local!(
            "constexpr int f(int){ return __builtin_is_constant_evaluated()?30:55; } ",
            "template<class T> auto sl(){ static const int v=f(T()); return v; }"
        ),
        units: local_unit!(""),
    };
    for standard in STANDARDS {
        let ran = Ran::new("local", form, standard, &[]);
        ran.assert_refused(&["m.cpp: no_longer_constant"]);
        assert_eq!(strs(ran.row(0), "no_longer_constant"), ["sl<int>()::v"]);
        assert!(strs(ran.row(0), "variables").is_empty());
        assert_eq!(get_u64(ran.row(0), "ordinary"), Some(0));

        let ran = Ran::new("local-ladders", form, standard, LADDERS);
        assert_eq!(ran.state(), "not_run", "{}{}", ran.stdout, ran.stderr);
        assert_eq!(get_str(&ran.summary, "stop_reason"), Some("reader_not_accepted"));
        let readers = get_field(&ran.summary, "not_accepted").unwrap();
        let Some(Value::Array(readers)) = get_field(readers, "readers") else { panic!() };
        let [reader] = &readers[..] else { panic!("{readers:?}") };
        assert!(get_str(reader, "main").unwrap().ends_with("/m.cpp"));
        let reason = get_field(reader, "reason").unwrap();
        assert_eq!(get_str(reason, "kind"), Some("derived_changed"));
        assert_eq!(get_field(&ran.summary, "overlay"), Some(&Value::Null));
        assert_eq!(get_field(&ran.summary, "changed_files"), Some(&Value::Array(vec![])));
        assert_eq!(ran.patch(), "", "nothing is published");

        // The twin, defined before the use: 30 -> 30 for both.
        Ran::new("local-twin", defined, standard, &[]).assert_published("none");
    }
}

/// KNOWN WRONG: published although g++ 30 -> 55 and clang 30 -> 55, at C++17,
/// C++20 and C++23. As above without `const`, and also `thread_local`, in a
/// lambda and in a member function. Kiln decides whether an initializer is a
/// constant when it can see the later definition of `f`, so its fact is
/// constant in both images. Kiln WP-5584 is to say dynamic after the move.
/// This test then fails, and each form is to be refused with
/// `no_longer_constant`, as the one above.
#[test]
fn a_variable_of_a_function_that_is_constant_only_to_kiln_is_missed() {
    let headers = [
        local!(
            "constexpr int f(int); ",
            "template<class T> auto sl(){ static int v=f(T()); return v; }"
        ),
        local!(
            "constexpr int f(int); ",
            "template<class T> auto sl(){ static thread_local int v=f(T()); return v; }"
        ),
        local!(
            "constexpr int f(int); ",
            "template<class T> auto sl(){ return []{ static int v=f(T()); return v; }(); }"
        ),
        local!(
            "constexpr int f(int); ",
            "template<class T> struct S{ static auto g(){ static int v=f(T()); return v; } };
template<class T> auto sl(){ return S<T>::g(); }"
        ),
    ];
    for standard in STANDARDS {
        for header in headers {
            let form = Program { header, units: LATE };
            Ran::new("local-missed", form, standard, &[]).assert_published("none");
        }
    }
}

/// KNOWN WRONG: published although g++ 30 -> 55 and clang 30 -> 55, at C++17,
/// C++20 and C++23. An automatic `const` variable has no start-up, so no rule
/// about start-up sees it. WP-649 has the cause, and Kiln WP-5606 what Kiln
/// says about such a variable. A plain `int v` is no constant: 55 -> 55.
#[test]
fn an_automatic_constant_is_missed() {
    let form = Program {
        header: local!(
            "constexpr int f(int); ",
            "template<class T> auto sl(){ const int v=f(T()); return v; }"
        ),
        units: LATE,
    };
    for standard in STANDARDS {
        Ran::new("automatic", form, standard, &[]).assert_published("none");
    }
}

/// The owned `m.cpp` names a namespace that a moved header opens. Alone, it has
/// more errors than the front end's limit, 19.
macro_rules! names_moved {
    ($include:literal) => {
        concat!(
            $include,
            "using namespace legacy;
void u0(E); void u1(E); void u2(E); void u3(E); void u4(E); void u5(E);
void u6(E); void u7(E); void u8(E); void u9(E); void u10(E); void u11(E);
void u12(E); void u13(E); void u14(E); void u15(E); void u16(E); void u17(E);
void u18(E); void u19(E); void u20(E); void u21(E); void u22(E); void u23(E);
int x=hit(E{},0);
int a=next();
int q=X<long>::m;
int z=sizeof(C<int>);
int main(){ return a*16+X<int>::m*4+X<long>::m; }
"
        )
    };
}
const OPENS: &str = "#pragma once\n#include \"dep/d.h\"\nnamespace legacy{ struct E:B{}; }\n";

/// The second parse starts with every moved file that the survey read, as the
/// one of verify does. If it starts with the main file alone, it stops before
/// it can say which files it read, and each program is `undecided`. The second
/// run on a store has the first answer from the cache.
#[test]
fn a_unit_whose_owned_header_moves_with_it_is_decided() {
    let shapes: [(&str, &'static [(&str, &str)]); 3] = [
        ("header", &[("h.h", OPENS), ("m.cpp", names_moved!("#include \"h.h\"\n"))]),
        (
            "nested",
            &[
                ("k.h", OPENS),
                ("h.h", "#pragma once\n#include \"k.h\"\nnamespace legacy{ struct F; }\n"),
                ("m.cpp", names_moved!("#include \"h.h\"\n")),
            ],
        ),
        ("computed", &[("h.h", OPENS), ("m.cpp", names_moved!("#define H \"h.h\"\n#include H\n"))]),
    ];
    // The variables are declared constants: g++ 31 -> 31, clang 31 -> 31.
    let right = concat!(
        "inline int n=0; inline int next(){return ++n;}\n",
        "template<class T> struct X{ static constexpr int m=3; };\n",
        hit!(),
        "namespace acme{ int hit(const B&,C<int>); }\n"
    );
    // g++ 30 -> 39, clang 57 -> 54.
    let wrong = next!("namespace acme{ int hit(const B&,C<int>); }\n");
    for (shape, units) in shapes {
        for standard in STANDARDS {
            for (mode, options) in [("", &[][..]), ("-ladders", LADDERS)] {
                let program = Program { header: right, units };
                let ran = Ran::new(&format!("moved-{shape}{mode}"), program, standard, options);
                ran.assert_published("none");
                assert_eq!(ran.findings(), [""; 0]);
                assert_eq!(get_u64(ran.gate(), "parsed"), Some(1));
                assert!(ran.patch().contains("using namespace acme;"), "{}", ran.patch());
                let ran = Ran::again(ran.root, program, standard, options);
                ran.assert_published("none");

                let program = Program { header: wrong, units };
                let tag = format!("moved-{shape}-wrong{mode}");
                Ran::new(&tag, program, standard, options).assert_refused(ORDER);
            }
        }
    }
}

macro_rules! calls {
    ($($more:literal)?) => {
        concat!(
            r#"#include "own.h"
int g0(){ return legacy::f(0); }
int g1(){ return legacy::f(1); }
int g2(){ return legacy::f(2); }
int g3(){ return legacy::f(3); }
int g4(){ return legacy::f(4); }
int g5(){ return legacy::f(5); }
int g6(){ return legacy::f(6); }
int g7(){ return legacy::f(7); }
int g8(){ return legacy::f(8); }
int g9(){ return legacy::f(9); }
int g10(){ return legacy::f(10); }
int g11(){ return legacy::f(11); }
int g12(){ return legacy::f(12); }
int g13(){ return legacy::f(13); }
int g14(){ return legacy::f(14); }
int g15(){ return legacy::f(15); }
int g16(){ return legacy::f(16); }
int g17(){ return legacy::f(17); }
int g18(){ return legacy::f(18); }
"#,
            $($more,)?
            "int main(){ return g0(); }\n"
        )
    };
}

/// The owned header moves with the unit. The front end stops
/// at its twentieth error, so a main file that moves alone is parsed to its
/// end with 19 uses of the moved name and not with 20.
#[test]
fn a_unit_with_many_uses_of_a_moved_header_is_decided() {
    const HEADER: &str = "namespace legacy{ inline int f(int x){return x;} }\n";
    const UNITS: [(&str, &[(&str, &str)]); 2] = [
        ("19", &[("own.h", HEADER), ("m.cpp", calls!())]),
        ("20", &[("own.h", HEADER), ("m.cpp", calls!("int g19(){ return legacy::f(19); }\n"))]),
    ];
    for (uses, units) in UNITS {
        for standard in STANDARDS {
            for (mode, options) in [("", &[][..]), ("-ladders", LADDERS)] {
                // Nothing reads `dep/d.h`.
                let program = Program { header: "", units };
                let ran = Ran::new(&format!("uses-{uses}{mode}"), program, standard, options);
                ran.assert_published("none");
                assert_eq!(ran.findings(), [""; 0]);
                assert_eq!(get_u64(ran.gate(), "parsed"), Some(1));
                assert!(ran.patch().contains("namespace acme{ inline int f"), "{}", ran.patch());
            }
        }
    }
}

macro_rules! rejected {
    ($carrier:literal, $call:literal) => {
        rejected!($carrier, $call, "int z = sizeof(K<int>);\n")
    };
    ($carrier:literal, $call:literal, $last:literal) => {
        Program {
            header: "",
            units: &[(
                "m.cpp",
                concat!(
                    "inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 7 : 50);
template <class T> struct K { char c[&St<T>::v ? 1 : 2]; };
int touch(...);
namespace acme { int touch(const K<int>&); }
",
                    $carrier,
                    "namespace legacy { struct E { int v; }; }\n",
                    $call,
                    "int *b = &St<long>::v;
int *a = &St<int>::v;
",
                    $last,
                    "int main() { return n; }\n"
                ),
            )],
        }
    };
}

/// The call `touch(legacy::E{})` picks `::touch(...)` in both images. After the
/// move it also looks at `acme::touch(const K<int>&)`, rejects it, and in doing
/// so instantiates `K<int>`, which starts `St<int>::v` before `St<long>::v`.
/// The call resolves, and the gate withholds the image. With clang 19.1, g++
/// 13.3 and g++ 14.2, at -O0 and -O2, each form gives 7 -> 50, but `function`
/// 7 -> 7: its body is instantiated at the end of the unit. With ladders the
/// unit is not accepted when the call is in a concept or beside a candidate
/// that fails (`derived_indeterminate`), and the run stops before the gate.
#[test]
fn an_order_changed_by_a_rejected_candidate_is_not_published() {
    let forms = [
        ("direct", rejected!("", "static_assert(sizeof(touch(legacy::E{})) == 4);\n")),
        ("no-last", rejected!("", "static_assert(sizeof(touch(legacy::E{})) == 4);\n", "")),
        (
            "constexpr-function",
            rejected!(
                "template <class T> constexpr int f() { return sizeof(touch(T{})); }\n",
                "static_assert(f<legacy::E>() == 4);\n"
            ),
        ),
        (
            "function",
            rejected!(
                "template <class T> int f() { return sizeof(touch(T{})); }\n",
                "int y = f<legacy::E>();\n"
            ),
        ),
        (
            "class-constant",
            rejected!(
                "template <class T> struct Cc { static constexpr int k = sizeof(touch(T{})); };\n",
                "static_assert(Cc<legacy::E>::k == 4);\n"
            ),
        ),
        (
            "class-array",
            rejected!(
                "template <class T> struct Cc { char k[sizeof(touch(T{}))]; };\n",
                "static_assert(sizeof(Cc<legacy::E>) == 4);\n"
            ),
        ),
        (
            "variable",
            rejected!(
                "template <class T> constexpr int vv = sizeof(touch(T{}));\n",
                "static_assert(vv<legacy::E> == 4);\n"
            ),
        ),
        (
            "default-argument",
            rejected!(
                "template <class T, int = sizeof(touch(T{}))> int g(T) { return 1; }\n",
                "int y = g(legacy::E{});\n"
            ),
        ),
        (
            "return-type",
            rejected!(
                "template <class T> auto g(T t) -> decltype(touch(t)) { return 1; }\n",
                "int y = g(legacy::E{});\n"
            ),
        ),
        (
            "failed-candidate",
            rejected!(
                "struct W { template <class U, int = sizeof(touch(U{})), class = typename U::nope> W(U); };
int hit(W);
int hit(...);
template <class T> constexpr int f() { return sizeof(hit(T{})); }
",
                "static_assert(f<legacy::E>() == 4);\n"
            ),
        ),
    ];
    let concepts = [
        (
            "concept",
            rejected!(
                "template <class T> concept C = sizeof(touch(T{})) == 4;\n",
                "static_assert(C<legacy::E>);\n"
            ),
        ),
        (
            "requires",
            rejected!(
                "template <class T> concept C = requires (T t) { touch(t); };\n",
                "static_assert(C<legacy::E>);\n"
            ),
        ),
    ];
    let not_accepted = ["failed-candidate", "concept", "requires"];
    for standard in STANDARDS {
        let concepts = if standard == "c++17" { &[][..] } else { &concepts[..] };
        for &(tag, program) in forms.iter().chain(concepts) {
            for (mode, options) in [("", &[][..]), ("-ladders", LADDERS)] {
                let ran = Ran::new(&format!("rejected-{tag}{mode}"), program, standard, options);
                if not_accepted.contains(&tag) && !mode.is_empty() {
                    assert_eq!(get_str(&ran.summary, "stop_reason"), Some("reader_not_accepted"));
                    assert_eq!(ran.state(), "not_run");
                    assert_eq!(ran.patch(), "", "nothing is published");
                    continue;
                }
                ran.assert_refused(ORDER);
                assert_eq!(strs(ran.row(0), "variables"), ["St<int>::v", "St<long>::v"], "{tag}");
            }
        }
    }
}

macro_rules! in_file_order {
    ($what:literal) => {
        concat!(
            "template <class T, class U> struct dep_s { using type = U; };
template <class T, class U> using dep_t = typename dep_s<T, U>::type;
",
            $what,
            "struct B { };
constexpr int hit(const B&) { return 1; }
namespace legacy { }
namespace acme { constexpr int hit(const K<int>&) { return 1; } }
"
        )
    };
}

/// KNOWN WRONG: published although g++ 14.2 changes 7 -> 50 at -O0 and 50 -> 7
/// at -O2, at C++17, C++20 and C++23 (clang 19.1 7 -> 7; g++ 13.3 ignores the
/// attribute on an instantiated member, and the program does not link). The
/// entries of a named section are in the order in which the compiler defines
/// them. Both variables are declared `constexpr`, so nothing starts. WP-695 is
/// to count such variables. This test then fails, and the program is to be
/// refused. The twin without `constexpr` has the same values, and is refused
/// for its start-up.
#[test]
fn the_order_of_a_named_section_is_missed() {
    const CONSTEXPR: &str = in_file_order!(
        r#"template <class T> struct St { __attribute__((section("regset"), used)) static constexpr int v = sizeof(T) == 4 ? 7 : 50; };
extern const int __start_regset[];
template <class T> struct K { static constexpr const int *p = &St<dep_t<T, long>>::v; char c[p ? 1 : 2]; };
"#
    );
    const PLAIN: &str = in_file_order!(
        r#"template <class T> struct St { __attribute__((section("regset"), used)) static const int v; };
template <class T> const int St<T>::v = sizeof(T) == 4 ? 7 : 50;
extern const int __start_regset[];
template <class T> struct K { static constexpr const int *p = &St<dep_t<T, long>>::v; char c[p ? 1 : 2]; };
"#
    );
    let section = |header| Program {
        header,
        units: &[(
            "m.cpp",
            r#"#include "dep/d.h"
namespace legacy { struct E : B { int v; }; }
int x = hit(legacy::E{}) * 0;
const int *pa = &St<int>::v; const int *pb = &St<long>::v; int zz = sizeof(K<int>);
int main() { return __start_regset[0]; }
"#,
        )],
    };
    for standard in STANDARDS {
        for (mode, options) in [("", &[][..]), ("-ladders", LADDERS)] {
            let ran = Ran::new(&format!("section{mode}"), section(CONSTEXPR), standard, options);
            ran.assert_published("none");
            assert_eq!(ran.findings(), [""; 0]);
            Ran::new(&format!("section-plain{mode}"), section(PLAIN), standard, options)
                .assert_refused(ORDER);
        }
    }
}

/// KNOWN WRONG: published although g++ 13.3 and g++ 14.2 change 7 -> 50, at -O0
/// and -O2, at C++17, C++20 and C++23 (clang 19.1 7 -> 7). Each `put` writes an
/// entry of `.init_array` itself, and the entries run in the order in which the
/// compiler defines the functions. The gate does not read `asm`. WP-695 is to
/// count such functions. This test then fails, and the program is to be
/// refused.
#[test]
fn an_asm_that_writes_a_start_up_entry_is_missed() {
    const ASM: Program = Program {
        header: in_file_order!(
            r#"inline int n = 7;
template <class T> void reg() { n = sizeof(T) == 4 ? 50 : 7; }
template <class T> void put() {
  __asm__(".pushsection .init_array,\"aw\"\n.quad %c0\n.popsection" :: "i"(&reg<T>));
}
template <class T> auto touch() { return &put<T>; }
template <class T> struct K { char c[sizeof(touch<dep_t<T, long>>())]; };
"#
        ),
        units: &[(
            "m.cpp",
            r#"#include "dep/d.h"
namespace legacy { struct E : B { int v; }; }
int x = hit(legacy::E{}) * 0;
void (*pa)() = &put<int>; void (*pb)() = &put<long>; int zz = sizeof(K<int>);
int main() { return n; }
"#,
        )],
    };
    for standard in STANDARDS {
        for (mode, options) in [("", &[][..]), ("-ladders", LADDERS)] {
            let ran = Ran::new(&format!("asm{mode}"), ASM, standard, options);
            ran.assert_published("none");
            assert_eq!(ran.findings(), [""; 0]);
        }
    }
}

/// `slip verify` accepts the move of `CLASS_ASKED`, whose values are g++ 30 ->
/// 39 and clang 57 -> 54. Its output says what it did not compare, once, when
/// it compared a unit, and its exit code and report are as without that line.
#[test]
fn a_verify_by_hand_says_that_it_did_not_compare_the_start_up_order() {
    const NOTE: &str = "note: the start-up order of instantiated variables was not compared; \
                        `slip migrate run` compares it";
    let by_hand = |tag: &str, standard: &str, moved: &dyn Fn(&str) -> String| {
        let root = test_root(&format!("wp631-by-hand-{tag}-{standard}"));
        let (pre, post) = (root.join("pre"), root.join("post"));
        let (unit, text) = CLASS_ASKED.units[0];
        for (tree, text) in [(&pre, text.to_owned()), (&post, moved(text))] {
            fs::create_dir_all(tree.join("dep")).unwrap();
            fs::write(tree.join("dep/d.h"), CLASS).unwrap();
            fs::write(tree.join(unit), text).unwrap();
        }
        let cdb = write_cdb_standard(&pre, oracle::oracle().as_command_word(), &[unit], standard);
        let rules = root.join("rules.txt");
        fs::write(&rules, "relocate legacy => :: acme\nenumerate\n").unwrap();
        let (store, declared) = (root.join("store"), root.join("rules.decl"));
        let slip = |words: &[&str], paths: &[(&str, &Path)]| {
            let mut args = os(words);
            for (flag, path) in paths {
                args.push(flag.into());
                args.push(path.as_os_str().to_owned());
            }
            run_slip_env(&args, None)
        };
        let (code, out, err) =
            slip(&["parse", "-j", "1"], &[("--db", &cdb), ("--store", &store), ("--owned", &pre)]);
        assert_eq!(code, 0, "{out}{err}");
        let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim();
        let images = [("--store", store.as_path()), ("--root", &pre), ("--post", &post)];
        let (code, out, err) = slip(
            &["declare", "--plan", plan],
            &[&images[..], &[("--from", &rules), ("--out", &declared), ("--owned", &pre)]].concat(),
        );
        assert_eq!(code, 0, "{out}{err}");
        let (code, out, err) = slip(
            &["verify", "-j", "1", "--plan", plan],
            &[&images[..], &[("--declared", &declared)]].concat(),
        );
        let notes = out.lines().filter(|l| *l == NOTE).count();
        assert!(!err.contains("start-up order"), "{err}");
        (code, out.lines().last().unwrap().to_owned(), notes)
    };
    let moved = |text: &str| {
        text.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::")
    };
    for standard in STANDARDS {
        let verified = by_hand("verified", standard, &moved);
        assert_eq!(verified, (0, "verdict verified".to_owned(), 1));
        let changed = by_hand("changed", standard, &|t| moved(t).replace("a*16", "a*8"));
        assert_eq!(changed, (1, "verdict not verified".to_owned(), 1));
        // No unit was compared.
        let broken = by_hand("broken", standard, &|t| moved(t).replace("next()", "nxt()"));
        assert_eq!((broken.0, broken.2), (1, 0), "{}", broken.1);
    }
}
