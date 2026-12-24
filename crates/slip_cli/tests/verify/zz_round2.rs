//! Probes of the failed-lookup tests: the other standards, every program
//! without what opens the destination, and what turns the new refusals.
use super::*;

/// Prints and returns the verdicts, one by one.
fn said(name: &str, standard: &str, programs: &[Program]) -> Vec<(String, String)> {
    let f = Fixture::new(&format!("zz-r2-{name}-{standard}"));
    write(&f, programs, standard);
    let v = verdicts(&f, programs, MOVE);
    let v: Vec<_> = programs.iter().map(|p| p.name.clone()).zip(v).collect();
    for (n, s) in &v {
        println!("ZZ {name} {standard} {n}: {s}");
    }
    v
}

#[test]
fn zz_known_wrong_at_the_other_standards() {
    let mut c17 = programs::known_wrong();
    c17.retain(|p| p.name != "requires" && p.name != "explicit_constraint");
    check_at("c++17", "zz-known", &c17, MOVE);
    check_at("c++23", "zz-known", &programs::known_wrong(), MOVE);
    let mut first = programs::a_trial_with_a_side_effect();
    first.extend(programs::declared_before_the_use());
    check_at("c++23", "zz-every", &first, MOVE);
    first.retain(|p| p.name != "requires_first");
    check_at("c++17", "zz-every", &first, MOVE);
    check_at("c++17", "zz-two", &programs::two_values_of_a_constant(), MOVE);
    check_at("c++23", "zz-two", &programs::two_values_of_a_constant(), MOVE);
}

#[test]
fn zz_alone_of_every_right_image_and_operand() {
    // An indeterminate one needs a line in `every-cause.txt` for this fixture.
    let decided = |programs: Vec<Program>| -> Vec<_> {
        programs.iter().map(Program::alone).filter(|p| p.said == VERIFIED).collect()
    };
    let right = decided(programs::right_images());
    check("zz-alone-right", &right, MOVE);
    let operand = decided(programs::behind_a_failed_operand());
    check("zz-alone-operand", &operand, MOVE);
}

#[test]
fn zz_what_turns_the_new_refusals() {
    let mut all = Vec::new();
    for p in programs::declared_before_the_use() {
        let hit = "namespace acme { int hit(Any); }";
        assert!(p.dep.contains(hit));
        for (with, text) in
            [("nothing", ""), ("empty", "namespace acme { }"), ("legacy", "namespace legacy { }")]
        {
            let name = format!("{}_{with}", p.name);
            all.push(Program { name, dep: p.dep.replace(hit, text), ..p.clone() });
        }
    }
    for p in programs::a_trial_with_a_side_effect() {
        let class = "{ char c[&St<T>::v ? 1 : 2]; }";
        assert!(p.dep.contains(class));
        all.push(Program {
            name: format!("{}_no_device", p.name),
            dep: p.dep.replace(class, "{ }"),
            ..p.clone()
        });
        let start = "int St<T>::v = (n = 50);";
        assert!(p.dep.contains(start));
        all.push(Program {
            name: format!("{}_no_effect", p.name),
            dep: p.dep.replace(start, "int St<T>::v = 5;"),
            ..p
        });
    }
    said("turn", "c++20", &all);
}

#[test]
fn zz_other_calls_with_an_explicit_constructor() {
    let dep = "struct X { explicit constexpr X() {} explicit constexpr X(int) {} };
struct Y { constexpr Y() {} constexpr Y(int) {} };
namespace acme { constexpr int k(X, int) { return 9; } }
";
    let forms = [
        (
            "concept",
            "template <class T> concept C = requires(T x) { k(LIST, x); };
template <class T> constexpr int g(T) { return C<T> ? 7 : 50; }",
        ),
        ("plain", "template <class T> constexpr int g(T x) { return k(LIST, x); }"),
        (
            "constraint",
            "template <class T> constexpr int g(T x) \
          { if constexpr (requires { k(LIST, x); }) return 7; else return 50; }",
        ),
        (
            "deduction",
            "template <class T> constexpr auto h(T x, int) -> decltype(k(LIST, x)) { return 7; }
template <class T> constexpr int h(T, long) { return 50; }
template <class T> constexpr int g(T x) { return h(x, 0); }",
        ),
    ];
    let mut all = Vec::new();
    for (name, form) in forms {
        for (list, text) in [("empty", "{}"), ("int", "{1}")] {
            all.push(Program {
                name: format!("{name}_{list}"),
                dep: dep.to_owned(),
                main: format!("#include \"HEADER\"\nnamespace legacy {{\nconstexpr int k(Y, int) {{ return 7; }}\n{}\n}}\nint main() {{ return legacy::g(0); }}\n", form.replace("LIST", text)),
                clang: [7, 7],
                gcc: [7, 50],
                said: VERIFIED,
            });
        }
    }
    let v = said("explicit", "c++20", &all);
    assert!(v.iter().all(|(_, s)| s == VERIFIED), "{v:?}");
}
