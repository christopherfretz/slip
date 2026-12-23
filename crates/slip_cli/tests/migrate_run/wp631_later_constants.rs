//! A member of a class template whose initializer names a constant that the
//! unit defines after the first instantiation (`spec/landed/migrate/WP-631.md`).
//!
//! `k` is not dependent, so what it is where the template is instantiated
//! decides whether `X<int>::m` is a constant. In each program the lookup asks
//! for that member before the ordinary variable `a` only after the move, and
//! `a` reads it. The exits before and after the move, at C++17, C++20 and
//! C++23 and at -O0 and -O2:
//!
//! | `k` is defined | `X<int>` | g++ 13.3, 14.2 | clang 19.1 |
//! |---|---|---|---|
//! | later | explicitly instantiated before | 7 -> 77 | 7 -> 7, 77 -> 77 at -O2 |
//! | later | instantiated by its use | 7 -> 77 | 77 -> 77 |
//! | before the template | both ways | 77 -> 77 | 77 -> 77 |

use super::*;

/// `$k` is written after the first use, or as `$first` before the template.
macro_rules! named {
    ($first:literal, $explicit:literal, $k:literal, $class:literal, $type:literal, $init:literal,
     $part:literal) => {
        Program {
            header: concat!(
                "extern const int k",
                $first,
                ";\n",
                $class,
                "template<class T> struct X{ static ",
                $type,
                " m; }; template<class T> ",
                $type,
                " X<T>::m",
                $init,
                ";
template<class T> auto af(){ return X<T>::m",
                $part,
                "; }
template<class T> struct C{ decltype(af<T>()) k; };
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
namespace legacy{ } namespace acme{ int hit(const B&,C<int>); }
"
            ),
            units: &[(
                "m.cpp",
                concat!(
                    r#"#include "dep/d.h"
namespace legacy{ struct E:B{}; }
int x=hit(legacy::E{},0);
int rd(); int a=rd();
"#,
                    $explicit,
                    "int z=sizeof(C<int>);\n",
                    $k,
                    "int rd(){ return X<int>::m",
                    $part,
                    "; }
int main(){ return a*10+X<int>::m",
                    $part,
                    "; }
"
                ),
            )],
        }
    };
}
macro_rules! forms {
    ($first:literal, $explicit:literal, $k:literal) => {
        [
            ("scalar", named!($first, $explicit, $k, "", "int", "=k", "")),
            (
                "aggregate",
                named!($first, $explicit, $k, "struct A{ int a,b; };\n", "A", "={k,1}", ".a"),
            ),
            (
                "constructor",
                named!(
                    $first,
                    $explicit,
                    $k,
                    "struct A{ int a; constexpr A(int v):a(v){} };\n",
                    "A",
                    "{k}",
                    ".a"
                ),
            ),
        ]
    };
}

#[track_caller]
fn refused(what: &str, programs: &[(&str, Program)]) {
    for (form, program) in programs {
        for standard in STANDARDS {
            for (mode, options) in [("", &[][..]), ("-ladders", LADDERS)] {
                let tag = format!("later-{what}-{form}{mode}");
                Ran::new(&tag, *program, standard, options).assert_refused(ORDER);
            }
        }
    }
}

/// g++ and clang start the member. No reader of a front end's "constant" may
/// publish these.
#[test]
fn a_constant_defined_after_an_explicit_instantiation_is_no_constant() {
    refused("explicit", &forms!("", "template struct X<int>;\n", "extern const int k=7;\n"));
}

/// g++ starts the member and clang does not, so the unit stays refused as
/// long as the compilers differ.
#[test]
fn a_constant_defined_after_the_use_that_instantiates_is_no_constant_to_all() {
    refused("use", &forms!("", "", "extern const int k=7;\n"));
}

/// COUNTED TODAY: a constant to every compiler, and no declaration says so.
/// These are published once the front end tells such a constant apart.
#[test]
fn a_constant_defined_before_the_template_is_counted() {
    refused("control-explicit", &forms!("=7", "template struct X<int>;\n", ""));
    refused("control-use", &forms!("=7", "", ""));
}
