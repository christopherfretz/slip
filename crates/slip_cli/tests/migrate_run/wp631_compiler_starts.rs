//! Starts that a compiler makes where the front end says constant
//! (`spec/landed/migrate/WP-631.md`).
//!
//! In each program the lookup asks for `X<int>::m`, and before the ordinary
//! variable `a` only after the move. g++ gives `m` its value at run time, or
//! registers its destructor. clang does neither. The exits are those of g++
//! 14.2 before and after the move, at -O0 and -O2, and g++ 13.3 has the same.
//! clang 19.1 exits with one value for both images: the second one of the row,
//! and 0 in the two rows with a destructor.
//!
//! No program demands a constant, so each one is refused.

use super::engine::ENGINE;
use super::*;

struct Row {
    tag: &'static str,
    /// Nothing runs by the front end's word. It says so of the values here,
    /// but not of the destructors.
    only_undeclared: bool,
    /// g++, before and after the move.
    exits: (u8, u8),
    /// Those at which the exits differ.
    standards: &'static [&'static str],
    header: &'static str,
    unit: &'static [(&'static str, &'static str)],
}

/// `$asked` is what the lookup asks for.
macro_rules! asks {
    ($what:expr, $asked:literal) => {
        concat!(
            $what,
            "template<class T> auto af(){ return ",
            $asked,
            "; }
template<class T> struct C{ decltype(af<T>()) k; };
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
namespace legacy{ } namespace acme{ int hit(const B&,C<int>); }
"
        )
    };
}
/// `m` is initialized with `$init`.
macro_rules! member {
    ($what:literal, $type:literal, $init:literal) => {
        asks!(
            concat!(
                $what,
                "\ntemplate<class T> struct X{ static ",
                $type,
                " m; }; template<class T> ",
                $type,
                " X<T>::m",
                $init,
                ";\n"
            ),
            "X<T>::m"
        )
    };
}
/// `a` reads the value of `X<int>::m`, which is `$value`.
macro_rules! reads {
    ($value:literal) => {
        &[(
            "m.cpp",
            concat!(
                r#"#include "dep/d.h"
namespace legacy{ struct E:B{}; }
int x=hit(legacy::E{},0);
int rd(); int a=rd();
int z=sizeof(C<int>);
int rd(){ return "#,
                $value,
                "; }
int main(){ return a*10+",
                $value,
                "; }
"
            ),
        )]
    };
}
/// The destructors of two instantiated variables and of `a` run. `$type` has
/// an `R`.
macro_rules! destroyed {
    ($what:literal, $type:literal, $init:literal) => {
        asks!(
            concat!(
                r#"extern "C" [[noreturn]] void _Exit(int);
inline int s=0; struct R{ int v; constexpr R(int i):v(i){}
constexpr ~R(){ if(!__builtin_is_constant_evaluated()) s=s*4+v; } };
struct Z{ ~Z(){ _Exit(s); } }; __attribute__((init_priority(101))) Z z0;
"#,
                $what,
                "template<class T> struct X{ static ",
                $type,
                " m; }; template<class T> ",
                $type,
                " X<T>::m",
                $init,
                ";\n"
            ),
            "&X<T>::m"
        )
    };
}
macro_rules! destroys {
    ($a:literal) => {
        &[(
            "m.cpp",
            concat!(
                r#"#include "dep/d.h"
namespace legacy{ struct E:B{}; }
int x=hit(legacy::E{},0);
"#,
                $a,
                "
auto* q=&X<long>::m;
int z=sizeof(C<int>);
int main(){}
"
            ),
        )]
    };
}

const ROWS: [Row; 9] = [
    // A table of string references, as LLVM writes them.
    Row {
        tag: "strings",
        only_undeclared: true,
        exits: (3, 33),
        standards: &STANDARDS,
        header: asks!(
            r#"#include <string>
struct Ref{ const char* p; unsigned long n;
constexpr Ref(const char* s): p(s), n(s ? std::char_traits<char>::length(s) : 0){} };
template<class T> struct X{ static const Ref t[2]; static constexpr const Ref& m=t[1]; };
template<class T> const Ref X<T>::t[2]={"a","abc"};
"#,
            "X<T>::m"
        ),
        unit: reads!("int(X<int>::m.n)"),
    },
    Row {
        tag: "overflow",
        only_undeclared: true,
        exits: (3, 33),
        standards: &STANDARDS,
        header: member!(
            "constexpr int f(double d){ return d*1e308*10>1?3:4; }",
            "int",
            "=f(sizeof(T))"
        ),
        unit: reads!("X<int>::m"),
    },
    Row {
        tag: "division-by-zero",
        only_undeclared: true,
        exits: (1, 11),
        standards: &STANDARDS,
        header: member!("", "double", "=1.0/0.0*sizeof(T)"),
        unit: reads!("int(X<int>::m>1)"),
    },
    // g++ gives a loop up 262,144 times round.
    Row {
        tag: "loop-for",
        only_undeclared: true,
        exits: (3, 33),
        standards: &STANDARDS,
        header: member!(
            "constexpr int f(int n){ int r=0; for(int i=0;i<n;++i) ++r; return r/100000; }",
            "int",
            "=f(300000)"
        ),
        unit: reads!("X<int>::m"),
    },
    Row {
        tag: "loop-while",
        only_undeclared: true,
        exits: (3, 33),
        standards: &STANDARDS,
        header: member!(
            "constexpr int f(int n){ int r=0; while(r<n) ++r; return r/100000; }",
            "int",
            "=f(300000)"
        ),
        unit: reads!("X<int>::m"),
    },
    Row {
        tag: "loop-constructor",
        only_undeclared: true,
        exits: (3, 33),
        standards: &STANDARDS,
        header: member!(
            "struct R{ int v; constexpr R(int n):v(0){ for(int i=0;i<n;++i) ++v; v/=100000; } };",
            "R",
            "(300000)"
        ),
        unit: reads!("X<int>::m.v"),
    },
    // From C++20 on it is a constant to g++ too: 33 -> 33.
    Row {
        tag: "shift",
        only_undeclared: true,
        exits: (3, 33),
        standards: &["c++17"],
        header: member!("constexpr int f(int n){ return 5+(n<<1); }", "int", "=f(-1)"),
        unit: reads!("X<int>::m"),
    },
    Row {
        tag: "destructor",
        only_undeclared: false,
        exits: (30, 57),
        standards: &["c++20", "c++23"],
        header: destroyed!("", "R", "(sizeof(T)==4?1:3)"),
        unit: destroys!("R a(2);"),
    },
    Row {
        tag: "destructor-of-a-member",
        only_undeclared: false,
        exits: (30, 57),
        standards: &["c++20", "c++23"],
        header: destroyed!("struct W{ R r; };\n", "W", "={sizeof(T)==4?1:3}"),
        unit: destroys!("W a{2};"),
    },
];

/// Each row of `ROWS` is refused, with and without ladders. With them another
/// rule comes first for `strings` from C++20 on:
/// verify does not accept a unit of `<string>` there.
#[track_caller]
fn rows_at(standard: &str) {
    let rows: Vec<&Row> = ROWS.iter().filter(|r| r.standards.contains(&standard)).collect();
    assert_eq!(rows.len(), if standard == "c++17" { 7 } else { 8 });
    for row in rows {
        assert_ne!(row.exits.0, row.exits.1, "{}: a row is a wrong program", row.tag);
        let program = Program { header: row.header, units: row.unit };
        for (mode, options) in [("", &[][..]), ("-ladders", LADDERS)] {
            let tag = format!("compiler-{}{mode}", row.tag);
            let ran = Ran::new(&tag, program, standard, options);
            if row.tag == "strings" && standard != "c++17" && !mode.is_empty() {
                let stop = get_str(&ran.summary, "stop_reason");
                assert_eq!(stop, Some("reader_not_accepted"), "{tag}");
                assert_eq!(ran.patch(), "", "nothing is published");
                continue;
            }
            ran.assert_refused(ORDER);
            let only = get_field(ran.row(0), "only_undeclared");
            assert_eq!(only, Some(&Value::Bool(row.only_undeclared)), "{tag} {standard}");
        }
    }
}

#[test]
fn a_start_that_only_a_compiler_makes_cxx17() {
    rows_at("c++17");
}

#[test]
fn a_start_that_only_a_compiler_makes_cxx20() {
    rows_at("c++20");
}

#[test]
fn a_start_that_only_a_compiler_makes_cxx23() {
    rows_at("c++23");
}

/// `X<int>::m` reads the ordinary variable `k`, and the unit asks for it after
/// the move in the lookup already.
macro_rules! beside {
    ($variables:expr) => {
        Program {
            header: "extern int k;
template<class T> struct X{ static int m; };
template<class T> int X<T>::m=k+1;
template<class T> int g2(){ return X<T>::m; } template<class T> int g1(){ return g2<T>(); }
template<class T> auto af(){ return X<T>::m; }
template<class T> struct C{ decltype(af<T>()) k; };
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
namespace legacy{ } namespace acme{ int hit(const B&,C<int>); }
",
            units: &[(
                "m.cpp",
                concat!(
                    r#"#include "dep/d.h"
namespace legacy{ struct E:B{}; }
using U=decltype(hit(legacy::E{},0));
"#,
                    $variables,
                    "int main(){ return g1<int>(); }\n"
                ),
            )],
        }
    };
}

/// `m` starts, as `v` has its value only later. `h` uses it before that.
macro_rules! late {
    ($h:literal, $k:literal) => {
        concat!(
            "int run(){ return 7; }
extern const int v;
static const int m=v+1;
int h(){ return ",
            $h,
            "; }
extern const int v=4;
int k=",
            $k,
            ";\n"
        )
    };
}

/// KNOWN WRONG in Kiln, not in the outcome: Kiln calls `k` constant, and all
/// three compilers start it. g++ 13.3 and 14.2 change 8 -> 1. The unit is
/// refused only because `m` is an ordinary start too. Where `h` returns `m+1`,
/// Kiln is right, but not with `-w`, which is there for warnings alone. The
/// count shows it: when Kiln says that `k` starts, each 1 becomes 2.
/// When an ordinary variable has to be declared constant too, `v` and `k`
/// count whatever Kiln says, and the count is 3 in all three rows.
#[test]
fn a_start_that_kiln_calls_constant_is_covered_by_another_start() {
    let sum = beside!(late!("m+1", "__builtin_constant_p(m)?6:run()"));
    let plain = beside!(late!("m", "__builtin_constant_p(m)?6:run()"));
    for standard in STANDARDS {
        for (mode, options) in [("-engine", ENGINE), ("", &[][..]), ("-ladders", LADDERS)] {
            for (tag, program, arguments, ordinary) in [
                ("sum", sum, &[standard][..], 2),
                ("sum-w", sum, &[standard, "-w"], 1),
                ("plain", plain, &[standard], 1),
            ] {
                let tag = format!("constant-p-{tag}{mode}");
                let root = written(&tag, program, standard);
                let ran = Ran::to("acme", root, program, arguments, options);
                ran.assert_refused(ORDER);
                assert_eq!(strs(ran.row(0), "variables"), ["X<int>::m"], "{tag} {standard}");
                let counted = get_u64(ran.row(0), "ordinary");
                assert_eq!(counted, Some(ordinary), "{tag} {standard}");
            }
        }
    }
}

/// The controls keep their value (8 -> 8 with all three compilers). With
/// `k = 7`, `m` is the only ordinary start, and the unit is refused. Without
/// `m` nothing is beside `X<int>::m`, and the move is published.
/// When an ordinary variable has to be declared constant too, `k` and `v`
/// count: 3 with `m`, and without it the unit is refused, with 1.
#[test]
fn a_literal_beside_an_instantiated_start_is_no_start() {
    for standard in STANDARDS {
        for (mode, options) in [("-engine", ENGINE), ("", &[][..]), ("-ladders", LADDERS)] {
            let tag = format!("literal-m{mode}");
            let ran = Ran::new(&tag, beside!(late!("m+1", "7")), standard, options);
            ran.assert_refused(ORDER);
            assert_eq!(get_u64(ran.row(0), "ordinary"), Some(1), "{tag} {standard}");
            let ran = Ran::new(&format!("literal{mode}"), beside!("int k=7;\n"), standard, options);
            ran.assert_published("none");
        }
    }
}
