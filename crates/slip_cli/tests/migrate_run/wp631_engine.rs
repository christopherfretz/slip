//! What the judged engine (WP-584) does with programs that ordinary mode publishes
//! although the move changes them (`spec/landed/migrate/WP-631.md`). Nothing
//! starts in them, or nothing that the gate sees.

use super::*;

pub(super) const ENGINE: &[&str] = &["--judged-control", "--judge-rounds", "10"];

/// The run's stop reason and whether anything is published.
fn outcome(tag: &str, program: Program, standard: &str, options: &[&str]) -> (String, bool) {
    let ran = Ran::new(tag, program, standard, options);
    let overlay = ran.summary.get("overlay") != Some(&Value::Null);
    assert_eq!(overlay, !ran.patch().is_empty(), "{tag} {standard}");
    (get_str(&ran.summary, "stop_reason").unwrap().to_owned(), overlay)
}

/// `$asked` is the bound of an array in a default argument, so the lookup
/// that the move adds instantiates it.
macro_rules! asks {
    ($what:literal, $parameter:literal, $asked:literal) => {
        concat!(
            $what,
            "struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
namespace legacy{ } namespace acme{ template<class T> int hit(const B&,",
            $parameter,
            ",char(*)[",
            $asked,
            "]=0); }\n"
        )
    };
}

/// After the move a template is instantiated before its partial
/// specialization, or before the type it asks about is complete. The exits
/// before and after the move, at C++17, C++20 and C++23:
///
/// - `partial` and `variable-partial`: clang 19.1 50 -> 7, and g++ 13.3 and
///   14.2 do not compile the image;
/// - `complete`: 7 -> 50 with all three.
///
/// The engine publishes nothing. Ordinary mode publishes them.
#[test]
fn the_engine_withholds_an_instantiation_that_comes_too_early() {
    let programs = [
        (
            "partial",
            Program {
                header: asks!(
                    "template<class T> struct PS{ static constexpr int v=7; };\n",
                    "T",
                    "PS<T*>::v"
                ),
                units: &[(
                    "m.cpp",
                    r#"#include "dep/d.h"
namespace legacy{ struct E:B{}; } using U0=decltype(hit(legacy::E{},0));
template<class T> struct PS<T*>{ static constexpr int v=50; };
int main(){ return PS<int*>::v; }
"#,
                )],
            },
        ),
        (
            "variable-partial",
            Program {
                header: asks!("template<class T> constexpr int pv=7;\n", "T", "pv<T*>"),
                units: &[(
                    "m.cpp",
                    r#"#include "dep/d.h"
namespace legacy{ struct E:B{}; } using U0=decltype(hit(legacy::E{},0));
template<class T> constexpr int pv<T*> =50;
int main(){ return pv<int*>; }
"#,
                )],
            },
        ),
        (
            "complete",
            Program {
                header: asks!(
                    "template<class T,class=void> struct SZ{ static constexpr int v=50; };
template<class T> struct SZ<T,decltype(void(sizeof(T)))>{ static constexpr int v=7; };
",
                    "T*",
                    "SZ<T>::v"
                ),
                units: &[(
                    "m.cpp",
                    r#"#include "dep/d.h"
namespace legacy{ struct E:B{}; } struct Late;
using U0=decltype(hit(legacy::E{},(Late*)0));
struct Late{};
int main(){ return SZ<Late>::v; }
"#,
                )],
            },
        ),
    ];
    for (tag, program) in programs {
        for standard in STANDARDS {
            let engine = outcome(&format!("early-{tag}-engine"), program, standard, ENGINE);
            assert_eq!(engine, ("rejected".to_owned(), false), "{tag} {standard}");
            let ordinary = outcome(&format!("early-{tag}"), program, standard, &[]);
            assert_eq!(ordinary, ("refusal_free".to_owned(), true), "{tag} {standard}");
        }
    }
}
