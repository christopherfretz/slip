//! Programs that the move changes and the gate does not see
//! (`spec/landed/migrate/WP-631.md`, section 4). Kiln WP-5584 owns the calls
//! of a function that is defined later, WP-695 the order of a section, and
//! WP-668 the constants in a class. The default member initializer waits for a
//! record of Kiln's, and the ordinary table for one or for another rule. When
//! the owner lands, its test fails, and the program is to be refused.
//!
//! The values are the exits before and after the move, of g++ 13.3, g++ 14.2
//! and clang 19.1, at -O0 and at C++17, C++20 and C++23.

use super::engine::ENGINE;
use super::*;

#[track_caller]
fn published(tag: &str, program: Program) {
    for standard in STANDARDS {
        for (mode, options) in [("-engine", ENGINE), ("", &[][..]), ("-ladders", LADDERS)] {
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
/// or through something constant. Kiln decides with the later definition in
/// sight and calls each one constant in both images. Kiln WP-5584 is to give
/// the record. The gate refuses the same change of a variable that is not in a
/// function, as that is not declared `constexpr`.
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
}

/// KNOWN WRONG: published although g++ 14.2 changes 8 -> 4 at -O0 and 4 -> 8 at
/// -O2 (clang 8 -> 8; with g++ 13.3 the program does not link). The variables
/// that a template puts in a named section are read as an array, and their
/// order there is that in which the compiler defines them. Both are declared
/// `constexpr`, so nothing starts. The twin without `constexpr` has the same
/// values, and is refused for its start-up.
#[test]
fn the_first_entry_of_a_section_is_missed() {
    macro_rules! section {
        ($member:literal) => {
            Program {
                header: concat!(
                    $member,
                    r#"extern const int __start_tab[];
template<class T> auto af(){ return &X<T>::m; } template<class T> struct C{ decltype(af<T>()) k; };
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
namespace legacy{ } namespace acme{ int hit(const B&,C<int>); }
"#
                ),
                units: &[(
                    "m.cpp",
                    r#"#include "dep/d.h"
namespace legacy{ struct E:B{}; }
int x=hit(legacy::E{},0);
const int* q=&X<long>::m;
int z=sizeof(C<int>);
const int* r=&X<int>::m;
int main(){ return __start_tab[0]; }
"#,
                )],
            }
        };
    }
    published(
        "section",
        section!(
            r#"template<class T> struct X{ __attribute__((section("tab"))) static constexpr int m=sizeof(T); };
"#
        ),
    );
    let twin = section!(
        r#"template<class T> struct X{ __attribute__((section("tab"))) static const int m; };
template<class T> const int X<T>::m=sizeof(T);
"#
    );
    for standard in STANDARDS {
        Ran::new("known-section-twin", twin, standard, &[]).assert_refused(ORDER);
    }
}

/// KNOWN WRONG: published although g++ changes 3 -> 33, at -O0 and -O2 (clang
/// 33 -> 33). A constant that is initialized in the class counts as one, and
/// g++ gives these their value at run time: a floating-point result that is
/// not finite, without a call; a loop that goes round more than 262,144 times;
/// and a builtin. A front-end record of such initializers is to tell them
/// apart.
#[test]
fn an_in_class_constant_that_only_clang_folds_is_missed() {
    macro_rules! in_class {
        ($what:literal, $init:literal) => {
            Program {
                header: concat!(
                    $what,
                    "template<class T> struct X{ static const int m=",
                    $init,
                    "; };
template<class T> const int X<T>::m;
template<class T> auto af(){ return &X<T>::m; } template<class T> struct C{ decltype(af<T>()) k; };
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
namespace legacy{ } namespace acme{ int hit(const B&,C<int>); }
"
                ),
                units: &[(
                    "m.cpp",
                    r#"#include "dep/d.h"
namespace legacy{ struct E:B{}; }
int x=hit(legacy::E{},0);
int rd(); int a=rd();
int z=sizeof(C<int>);
int rd(){ return *&X<int>::m; }
int main(){ return a*10+X<int>::m; }
"#,
                )],
            }
        };
    }
    published("in-class-overflow", in_class!("", "sizeof(T)*1e308>1?3:4"));
    published(
        "in-class-loop",
        in_class!(
            "constexpr int f(int n){ int r=0; for(int i=0;i<n;++i) ++r; return r?3:4; }\n",
            "f(300000)"
        ),
    );
    published(
        "in-class-builtin",
        in_class!("constexpr char os[3]={};\n", "__builtin_object_size(os,0)+0*sizeof(T)"),
    );
}

/// The unit asks for `X<long>::m`: after the move in the lookup already, and
/// before it only through two functions that `main` calls. `$class` stands
/// between the two. `n` has no initializer, so it is no start to a rule either
/// that asks ordinary variables to be declared constant.
macro_rules! beside {
    ($class:literal) => {
        Program {
            header: "inline int n; inline int next(){ return ++n; }
template<class T> struct X{ static int m; };
template<class T> int X<T>::m=next();
struct F{ int* p; template<class T> F(T):p(&X<T>::m){} };
template<class T> int g2(){ return X<T>::m; } template<class T> int g1(){ return g2<T>(); }
template<class T> auto af(){ return X<T>::m; }
template<class T> struct C{ decltype(af<T>()) k; };
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
namespace legacy{ } namespace acme{ int hit(const B&,C<long>); }
",
            units: &[(
                "m.cpp",
                concat!(
                    r#"#include "dep/d.h"
namespace legacy{ struct E:B{}; }
using U=decltype(hit(legacy::E{},0));
"#,
                    $class,
                    "int main(){ return g1<long>(); }\n"
                ),
            )],
        }
    };
}

/// KNOWN WRONG: published although g++ 13.3 and 14.2 change 2 -> 1, also at
/// -O2 (clang 1 -> 1). g++ defines what the default member initializer of `S`
/// calls, and with it starts `X<int>::m`, although no constructor of `S` is
/// used. Kiln defines nothing there, so the gate sees the one start
/// `X<long>::m` in both images.
#[test]
fn a_start_from_a_default_member_initializer_that_nothing_uses_is_missed() {
    published("initializer", beside!("struct S{ F f=1; };\n"));
}

/// The twins. Without the class the program keeps its value (1 -> 1). Where the
/// initializer names the member itself (g++ 2 -> 1, clang 1 -> 1), Kiln says
/// that it is used, and the unit is refused.
#[test]
fn a_member_that_a_default_member_initializer_names_is_a_start() {
    published("initializer-none", beside!(""));
    for standard in STANDARDS {
        for (mode, options) in [("-engine", ENGINE), ("", &[][..]), ("-ladders", LADDERS)] {
            let program = beside!("struct S{ int* p=&X<int>::m; };\n");
            let ran = Ran::new(&format!("initializer-named{mode}"), program, standard, options);
            ran.assert_refused(ORDER);
            assert_eq!(strs(ran.row(0), "variables"), ["X<int>::m", "X<long>::m"]);
        }
    }
}

/// `X<int>::m` reads a table of the unit. As in `beside`, the unit asks for it
/// after the move in the lookup already.
macro_rules! table {
    ($declared:literal) => {
        Program {
            header: "constexpr int len(const char* s){
  if(__builtin_is_constant_evaluated()){ int n=0; while(s[n]) ++n; return n; }
  return __builtin_strlen(s); }
struct V{ int n; constexpr V(const char* s):n(len(s)){} };
extern const V tab[2];
template<class T> struct X{ static int m; };
template<class T> int X<T>::m=tab[0].n+1;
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
                    $declared,
                    r#" V tab[2]={"ab","c"};
int main(){ return g1<int>(); }
"#
                ),
            )],
        }
    };
}

/// KNOWN WRONG: published although g++ 13.3 and 14.2 change 3 -> 1, also at
/// -O2 (clang 3 -> 3). g++ fills the ordinary table at run time, as its
/// elements' constructor asks whether it is evaluated as a constant. A
/// `std::string_view` table is such a one. Kiln calls the table constant, and
/// the gate takes that for an ordinary variable, so it sees the one start
/// `X<int>::m` in both images. When an ordinary variable has to be declared
/// constant too, the unit is refused, with one ordinary variable.
#[test]
fn an_ordinary_table_that_gcc_fills_at_run_time_is_missed() {
    published("table", table!("const"));
}

/// The twin: declared `constexpr`, the table is constant to g++ as well, and
/// the program keeps its value (3 -> 3 with all three).
#[test]
fn an_ordinary_table_that_is_declared_constexpr_is_published() {
    published("table-constexpr", table!("constexpr"));
}
