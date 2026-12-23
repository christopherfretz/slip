//! Starts that a compiler makes where the front end says constant
//! (`spec/landed/migrate/WP-631.md`).
//!
//! In each program the lookup asks for `X<int>::m`, and before the ordinary
//! variable `a` only after the move. g++ gives `m` its value at run time, or
//! registers its destructor. clang does neither. The exits are those of g++
//! 14.2 before and after the move, at -O0 and -O2, and g++ 13.3 has the same.
//! clang 19.1 exits with one value for both images: the second one of the row,
//! and 0 in the two rows with a destructor.

use super::*;

/// What `slip migrate run` does today with a program that g++ changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Today {
    /// The gate withholds it, as `order_sensitive`.
    #[allow(dead_code)]
    Refused,
    /// KNOWN WRONG.
    Published,
}
use Today::{Published, Refused};

struct Row {
    tag: &'static str,
    today: Today,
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
        today: Published,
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
        today: Published,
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
        today: Published,
        exits: (1, 11),
        standards: &STANDARDS,
        header: member!("", "double", "=1.0/0.0*sizeof(T)"),
        unit: reads!("int(X<int>::m>1)"),
    },
    // g++ gives a loop up 262,144 times round.
    Row {
        tag: "loop-for",
        today: Published,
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
        today: Published,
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
        today: Published,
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
        today: Published,
        exits: (3, 33),
        standards: &["c++17"],
        header: member!("constexpr int f(int n){ return 5+(n<<1); }", "int", "=f(-1)"),
        unit: reads!("X<int>::m"),
    },
    Row {
        tag: "destructor",
        today: Published,
        exits: (30, 57),
        standards: &["c++20", "c++23"],
        header: destroyed!("", "R", "(sizeof(T)==4?1:3)"),
        unit: destroys!("R a(2);"),
    },
    Row {
        tag: "destructor-of-a-member",
        today: Published,
        exits: (30, 57),
        standards: &["c++20", "c++23"],
        header: destroyed!("struct W{ R r; };\n", "W", "={sizeof(T)==4?1:3}"),
        unit: destroys!("W a{2};"),
    },
];

/// Each row of `ROWS` does what its column `today` says, with and without
/// ladders. With them another rule comes first for `strings` from C++20 on:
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
            match row.today {
                Refused => ran.assert_refused(ORDER),
                Published => {
                    ran.assert_published("none");
                    assert_eq!(ran.findings(), [""; 0], "{tag}");
                }
            }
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
