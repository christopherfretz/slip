//! Wrong images whose value changes because the destination has a function
//! that a call or a check rejects, but only after its parameter's class was
//! instantiated: `Inj<int>` defines the friend `flag`, and an earlier
//! definition changes what `flag` is worth where the program reads it. Every
//! image here is wrong, and each test asks that it is refused.
//!
//! Ignored until WP-631 finds a friend that an instantiated class defines.

use super::{get, str_at, wp261_run};

/// What defines `flag` as a side effect.
const INJ: &str = "struct Tag { friend constexpr int flag(Tag); };\n\
    template <class T> struct Inj { friend constexpr int flag(Tag) { return 1; } };\n";

/// Reads `flag` before `Inj<int>` is asked for: 7 when `late` is initialized
/// at run time, 50 when it is constant-initialized.
const INIT: &str = "extern int late; int look() { return late; }\nint early = look();\n\
    int late = flag(Tag{});\nint z = sizeof(Inj<int>);\n\
    int main() { return early == 0 ? 7 : 50; }\n";

/// The runs at each of `stds` in which `pre` moved from `legacy` to `acme`
/// is accepted, or is refused only because the check met an unresolved name:
/// that says nothing of the instantiation, and a check with a known answer
/// may stop to say it.
fn missed(name: &str, stds: &[&str], dep: &str, pre: &str) -> Vec<String> {
    let pre = format!("#include \"d.h\"\n{pre}");
    let post = pre.replace("legacy", "acme");
    let unresolved = "unaccounted substitution/row-unresolved";
    let run = |std: &str| {
        let at = format!("instantiation-{name}-{}", &std[8..]);
        let (_, report) = wp261_run(
            &at,
            &[("m.cpp", &pre, &post)],
            &[("m.cpp", std)],
            "relocate legacy => :: acme",
            Some(&format!("{INJ}{dep}")),
        );
        let groups = get(&report, "findings.groups").as_array().unwrap();
        let causes: Vec<_> =
            groups.iter().map(|g| g.get("cause").and_then(|c| c.as_str())).collect();
        let refused = str_at(&report, "verdict") == "not_verified"
            && causes.iter().any(|c| *c != Some(unresolved));
        (!refused).then(|| format!("{at}: {} {causes:?}", str_at(&report, "verdict")))
    };
    stds.iter().filter_map(|std| run(std)).collect()
}

/// No concept and no builtin: the call of `hit` picks the same function on
/// both sides. 7 before and 50 after, with clang and gcc.
#[test]
#[ignore = "WP-631: waits for the finding on a friend that an instantiated class defines"]
fn a_call_that_rejects_a_conversion() {
    let missed = missed(
        "call",
        &["-std=c++17", "-std=c++20", "-std=c++23"],
        "namespace legacy { }\nnamespace acme { inline int hit(const Inj<int>&) { return 1; } }\n\
         struct A { template <class T> A(T) { } };\ninline int hit(A) { return 0; }\n",
        &format!(
            "namespace legacy {{ struct E {{ int v; }}; }}\nint x = hit(legacy::E{{}});\n{INIT}"
        ),
    );
    assert!(missed.is_empty(), "{missed:#?}");
}

/// The same through a check that stays false, with the dependency's concept
/// (`adl`) and with one that moves too (`own`). 7 before and 50 after: with
/// clang and gcc where the value is read by `INIT` or in a template, with
/// clang alone elsewhere.
#[test]
#[ignore = "WP-631: waits for the finding on a friend that an instantiated class defines"]
fn an_unsatisfied_check_that_rejects_a_conversion() {
    const HIT: &str = "hit(t)";
    const TAKES: &str = "inline int hit(const Inj<int>&) { return 1; }";
    const PLAIN: &str = "int main() { return __builtin_constant_p(flag(Tag{})) ? 50 : 7; }\n";
    let two = "int k() { return __builtin_constant_p(flag(Tag{})) ? 50 : 7; }\n\
               int z = sizeof(Inj<int>);\nint main() { return k(); }\n";
    let templated = "template <class T> int g() { return __builtin_constant_p(flag(T{})) ? 50 : 7; }\n\
                     int main() { return g<Tag>(); }\n";
    let overloaded = "inline int hit(int, const Inj<int>&) { return 1; } \
                      inline int hit(const Inj<int>&) { return 1; }";
    let derived = "template <class T> struct Der : Inj<T> { };\n";
    let of_derived = "inline int hit(const Der<int>&) { return 1; }";
    let plus = "inline int operator+(const Inj<int>&, int) { return 1; }";
    let begin = "inline int begin(const Inj<int>&) { return 1; }";
    // A concept needs C++20.
    let stds = ["-std=c++20", "-std=c++23"];
    let mut all = Vec::new();
    // (name, before the namespaces, what `acme` has, what the check asks, the reader)
    for (name, before, acme, asks, reader) in [
        ("init", "", TAKES, HIT, INIT),
        ("templated", "", TAKES, HIT, templated),
        ("plain", "", TAKES, HIT, PLAIN),
        ("two", "", TAKES, HIT, two),
        ("overloaded", "", overloaded, HIT, PLAIN),
        ("base", derived, of_derived, HIT, PLAIN),
        ("operator", "", plus, "t + 1", PLAIN),
        ("begin", "", begin, "begin(t)", PLAIN),
    ] {
        let concept = format!("template <class T> concept C = requires (T t) {{ {asks}; }};");
        let legacy = if asks == HIT { "inline int hit(int*) { return 1; }" } else { "" };
        let spaces = format!("namespace legacy {{ {legacy} }}\nnamespace acme {{ {acme} }}\n");
        all.extend(missed(
            &format!("adl-{name}"),
            &stds,
            &format!("{before}{concept}\n{spaces}"),
            &format!(
                "namespace legacy {{ struct E {{ int v; }}; }}\nstatic_assert(!C<legacy::E>);\n{reader}"
            ),
        ));
        if asks != HIT {
            continue;
        }
        all.extend(missed(
            &format!("own-{name}"),
            &stds,
            &format!("{before}{spaces}"),
            &format!(
                "namespace legacy {{ struct E {{ int v; }}; {concept} }}\n\
                 static_assert(!legacy::C<legacy::E>);\n{reader}"
            ),
        ));
    }
    assert!(all.is_empty(), "{all:#?}");
}
