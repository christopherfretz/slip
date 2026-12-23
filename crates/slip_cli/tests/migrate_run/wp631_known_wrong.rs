//! Programs that the move changes and the gate does not see
//! (`spec/landed/migrate/WP-631.md`, section 4). WP-668 owns them. When it
//! lands these tests fail, and each program is to be refused.
//!
//! The values are the exits before and after the move, of g++ 13.3, g++ 14.2
//! and clang 19.1, at -O0 and at C++17, C++20 and C++23.

use super::*;

#[track_caller]
fn published(tag: &str, program: Program) {
    for standard in STANDARDS {
        for (mode, options) in [("", &[][..]), ("-ladders", LADDERS)] {
            let ran = Ran::new(&format!("known-{tag}{mode}"), program, standard, options);
            ran.assert_published("none");
            assert_eq!(ran.findings(), [""; 0], "{tag}{mode} {standard}");
        }
    }
}

/// `f` is defined after the lookup. `$v` is the initializer of a static
/// variable that is not `const`, and `$local` stands before it in the function.
macro_rules! late {
    ($what:literal, $local:literal, $v:literal) => {
        concat!(
            "constexpr int f(int);\n",
            $what,
            "template<class T> auto sl(){ ",
            $local,
            "static int v=",
            $v,
            "; return v; }
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
namespace legacy{ } namespace acme{
template<class T> int hit(const B&,T,char(*)[sizeof(sl<T>())]=0); }
"
        )
    };
}

/// KNOWN WRONG: published although g++ and clang change 30 -> 55. The move
/// makes a lookup instantiate a specialization before the constexpr function
/// that its initializer calls is defined. The initializer calls it directly,
/// or through something constant. The last program is `late_constexpr` of the
/// probes: `X<long>::m` reads `X<int>::m`, and g++ changes 5 -> 55 (clang
/// 55 -> 55). Kiln decides with the later definition in sight and calls each
/// one constant in both images. Kiln WP-5584 is to give the record.
#[test]
fn a_constant_that_calls_a_function_defined_later_is_missed() {
    const UNIT: &[(&str, &str)] = &[(
        "m.cpp",
        r#"#include "dep/d.h"
namespace legacy{ struct E:B{}; }
int x=sizeof(hit(legacy::E{},0));
constexpr int f(int){ return __builtin_is_constant_evaluated()?30:55; }
int main(){ return sl<int>(); }
"#,
    )];
    for (tag, header) in [
        ("direct", late!("", "", "f(T())")),
        (
            "member",
            late!(
                "template<class T> struct S{ static constexpr int g(){ return f(T()); } };\n",
                "",
                "S<T>::g()"
            ),
        ),
        (
            "local-class",
            late!("", "struct L{ static constexpr int g(){ return f(T()); } }; ", "L::g()"),
        ),
        ("lambda", late!("", "", "[]{ return f(T()); }()")),
        ("generic-lambda", late!("", "", "[](auto t){ return f(t); }(T())")),
    ] {
        published(tag, Program { header, units: UNIT });
    }
    published(
        "place",
        Program {
            header: "constexpr int f(int); int f(long);
template<class T> struct X{ static int m; }; template<class T> int X<T>::m=f(T());
template<class T> auto af(){ return X<T>::m; }
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
namespace legacy{ } namespace acme{
template<class T> int hit(const B&,T,char(*)[sizeof(af<T>())]=0); }
",
            units: &[(
                "m.cpp",
                r#"#include "dep/d.h"
namespace legacy{ struct E:B{}; }
int x=sizeof(hit(legacy::E{},0));
int z=sizeof(af<long>())+sizeof(af<int>());
constexpr int f(int){ return 5; }
int f(long){ return X<int>::m; }
int main(){ return X<long>::m*10+X<int>::m; }
"#,
            )],
        },
    );
}

/// KNOWN WRONG: published although g++ 14.2 changes 8 -> 4 at -O0 and 4 -> 8 at
/// -O2 (clang 8 -> 8; with g++ 13.3 the program does not link). The variables
/// that a template puts in a named section are read as an array, and their
/// order there is that in which the compiler defines them. Both are constant,
/// so nothing starts.
#[test]
fn the_first_entry_of_a_section_is_missed() {
    published(
        "section",
        Program {
            header: r#"template<class T> struct X{ __attribute__((section("tab"))) static int m; };
template<class T> int X<T>::m=sizeof(T);
extern int __start_tab[];
template<class T> auto af(){ return &X<T>::m; } template<class T> struct C{ decltype(af<T>()) k; };
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
namespace legacy{ } namespace acme{ int hit(const B&,C<int>); }
"#,
            units: &[(
                "m.cpp",
                r#"#include "dep/d.h"
namespace legacy{ struct E:B{}; }
int x=hit(legacy::E{},0);
int* q=&X<long>::m;
int z=sizeof(C<int>);
int* r=&X<int>::m;
int main(){ return __start_tab[0]; }
"#,
            )],
        },
    );
}
