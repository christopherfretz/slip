//! The publication gate for the start-up order of instantiated variables
//! (`spec/landed/migrate/WP-631.md`).
//!
//! In each program the move makes a call in `legacy` consider an overload of
//! `acme`, and that lookup asks for a template. The values in the comments
//! are the exits before and after the move, of g++ 14.2 and clang 19.1 at
//! C++17, C++20 and C++23.

use super::*;

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
const LADDERS: &[&str] = &["--site-ladders", "--judge-rounds", "10"];

/// `dep/d.h`, which is read-only, and the owned units.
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

impl Ran {
    fn new(tag: &str, program: Program, standard: &str, options: &[&str]) -> Ran {
        let root = test_root(&format!("wp631-{tag}-{standard}"));
        let src = root.join("src");
        fs::create_dir_all(src.join("dep")).unwrap();
        fs::write(src.join("dep/d.h"), program.header).unwrap();
        for (name, text) in program.units {
            fs::write(src.join(name), text).unwrap();
        }
        Ran::again(root, program, standard, options)
    }

    /// Runs on the tree and the store of an earlier run.
    fn again(
        root: case_scratch::Scratch,
        program: Program,
        standard: &str,
        options: &[&str],
    ) -> Ran {
        let src = root.join("src");
        let names: Vec<&str> = program.units.iter().map(|(name, _)| *name).collect();
        let cdb = write_cdb_standard(&src, oracle::oracle().as_command_word(), &names, standard);
        let mut args = os(&["migrate", "run", "-j", "1", "--from", "legacy", "--to", "acme"]);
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
const CLASS: &str = next!("namespace legacy{ } namespace acme{ int hit(const B&,C<int>); }\n");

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
    fs::write(&header, CLASS.replace("=next()", "=3")).unwrap();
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

/// Many instantiated variables, all constant.
const CONSTANT: Program = Program {
    header: concat!(
        member!("3"),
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

/// `u.cpp` starts nothing but `X<int>::m`, and only after the move. Its copy
/// is then started before `a` of `m.cpp` when `u.cpp` is linked first: g++
/// 6 -> 9, clang 9 -> 9.
#[test]
fn a_unit_that_begins_to_start_an_instantiated_variable_is_not_published() {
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
/// (`spec/landed/migrate/WP-631.md`).
#[test]
fn units_begin_hidden() {
    const HIDDEN: Program = Program {
        header: next!(
            "template<class T> decltype(typename T::nope(),hit(T(),0)) probe(T);
inline int probe(const B&){return 0;}
namespace legacy{ } namespace acme{ int hit(const B&,C<int>); }
"
        ),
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

const CONSTRUCTORS: Program = Program {
    header: "template <class T, class U> struct dep_s { using type = U; };
template <class T, class U> using dep_t = typename dep_s<T, U>::type;
inline int n = 7;
template <class T> __attribute__((constructor)) void reg() { n = sizeof(T) == 4 ? 50 : 7; }
template <class T> auto touch() { return &reg<T>; }
template <class T> struct K { char c[sizeof(touch<dep_t<T, long>>())]; };
struct B { };
constexpr int hit(const B&) { return 1; }
namespace legacy { }
namespace acme { constexpr int hit(const K<int>&) { return 1; } }
",
    units: &[(
        "m.cpp",
        r#"#include "dep/d.h"
namespace legacy { struct E : B { int v; }; }
int x = hit(legacy::E{}) * 0;
void (*pa)() = &reg<int>; void (*pb)() = &reg<long>; int zz = sizeof(K<int>);
int main() { return n; }
"#,
    )],
};

/// KNOWN WRONG: published although g++ 7 -> 50 and clang 7 -> 50 at -O0, at
/// C++17, C++20 and C++23. Two specializations of a function that runs before
/// `main` are defined in another order after the move. The gate asks for
/// variables, and a function is none. WP-668 is to count these functions too.
/// This test then fails, and the program is to be refused.
#[test]
fn a_function_that_runs_at_start_up_or_exit_is_missed() {
    for standard in STANDARDS {
        for (mode, options) in [("", &[][..]), ("-ladders", LADDERS)] {
            let ran = Ran::new(&format!("constructor{mode}"), CONSTRUCTORS, standard, options);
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
    let defined = Program {
        header: late!("constexpr int f(int){ return 5; } ", "const"),
        units: late_unit!(""),
    };
    for standard in STANDARDS {
        Ran::new("early", late, standard, &[]).assert_refused(ORDER);
        // The twin, defined before the use: 55 -> 55 for both.
        Ran::new("early-twin", defined, standard, &[]).assert_published("none");
    }
}

/// KNOWN WRONG: published although g++ 5 -> 55, at C++17, C++20 and C++23
/// (clang 55 -> 55). As above without `const`. clang makes `X<int>::m`
/// constant, because it instantiates the member at the end of the unit, where
/// `f` is defined. g++ does not. Kiln's fact is constant, and Kiln WP-5584 is
/// to change it. This test then fails, and the unit is to be refused.
#[test]
fn a_member_that_is_constant_only_by_its_place_is_missed() {
    let late = Program {
        header: late!("constexpr int f(int); ", ""),
        units: late_unit!("constexpr int f(int){ return 5; }\n"),
    };
    for standard in STANDARDS {
        Ran::new("by-place", late, standard, &[]).assert_published("none");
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
