//! WP-578. A moved overload can be lost to a call no edit touches: the
//! call then names another function, and the image is a different program.
//! `spec/landed/migrate/WP-578.md`.
use super::wp463_ladders::rows;
use super::wp571_split::{LADDERS, Run, migrate};
use super::*;

/// One opening of the namespace for each text.
fn legacy(texts: &[&str]) -> String {
    let opened: Vec<_> =
        texts.iter().map(|text| format!("namespace legacy {{ {text} }}\n")).collect();
    opened.concat()
}

const A: &str = "struct A {};";
const F: &str = "template <class T> int f(T) { return 4; }";
const CALL: &str = "template <class T> int call(T x) { return f(x); }";
const LATE: &str = "inline int f(A) { return 9; }";
const MAIN: &str = "int main() { return legacy::call(legacy::A{}); }\n";
const STAY: &str = "stay legacy::call\nstay legacy::A\n";
const LATE_NAME: &str = "legacy::f(legacy::A)";

/// The refutations by a changed name, as the names of the pinned movers.
fn callees(run: &Run) -> Vec<&str> {
    rows(&run.summary, "refutations")
        .iter()
        .map(|r| {
            assert_eq!(get_str(r, "cause"), Some("callee"), "{r:?}");
            assert_eq!(get_str(r, "why"), Some("names_another"));
            assert!(get_str(r, "pin").is_some(), "{r:?}");
            get_str(r, "name").unwrap()
        })
        .collect()
}

/// `migrate` compares what the sources and the image return.
fn ladders(name: &str, main: &str, extra: &[(&str, &str)], policy: &str) -> Run {
    let run = migrate(&format!("wp578-{name}"), main, extra, policy, LADDERS, None);
    let rounds = rows(&run.summary, "rounds");
    assert_eq!(rounds.len(), 1, "{name}: {:?}", run.summary);
    run
}

/// `f(A)` stays and the rest of what can move still does.
#[test]
fn wp578_a_kept_call_names_the_same_function() {
    let main = legacy(&[A, F, CALL, LATE]) + MAIN;
    let run = ladders("program", &main, &[], STAY);
    assert_eq!((run.code, run.stop()), (9, "refusal_free"), "{:?}", run.summary);
    assert_eq!(callees(&run), [LATE_NAME]);
    assert!(run.patch.contains("+namespace acme { template <class T> int f(T)"), "{}", run.patch);
    assert!(!run.patch.contains("int f(::legacy::A)"), "{}", run.patch);
    assert_eq!(run.side("movers").len(), 1);
    run.sides_agree();
    let [row] = rows(&run.summary, "refutations") else { unreachable!() };
    assert_eq!(rows(row, "before"), [Value::Str(LATE_NAME.into())]);
    assert_eq!(rows(row, "after"), [Value::Str("acme::f<legacy::A>(legacy::A)".into())]);
    assert!(get_str(row, "unit").unwrap().contains("legacy::call<legacy::A>"), "{row:?}");

    let run = migrate("wp578-program-ordinary", &main, &[], STAY, &[], None);
    assert_eq!(run.code, 9);
}

/// The call finds the overload where the image has it: through its
/// argument, by the forwarder before it, or at its old place. Nothing is
/// refuted.
#[test]
fn wp578_a_found_overload_moves() {
    let header = |rest: &str| format!("#pragma once\n#include \"a.h\"\n{}", legacy(&[rest]));
    let (a, b, c) = (
        format!("#pragma once\n{}", legacy(&[A])),
        format!("#pragma once\n#include \"a.h\"\n{}", legacy(&[F, CALL])),
        header("struct Other {}; inline int f(A) { return 9; }"),
    );
    let files = [("a.h", a.as_str()), ("b.h", b.as_str()), ("c.h", c.as_str())];
    let friend = legacy(&["struct A { friend int f(A); };", F, CALL, LATE]) + MAIN;
    let including = format!("#include \"b.h\"\n#include \"c.h\"\n{MAIN}");
    let both = "+namespace acme { inline int f(A) { return 9; } }\n";
    // The plan alone keeps the overload of the other three.
    let first = "+namespace acme { template <class T> int f(T) { return 4; } }";
    let beside = "+namespace acme { struct Other {}; } namespace legacy { inline int f(A)";
    let programs = [
        (
            "argument-moves",
            legacy(&[A, F, CALL, LATE]) + MAIN,
            &[][..],
            "stay legacy::call\n",
            both,
        ),
        ("declared-before", legacy(&[A, F, LATE, CALL]) + MAIN, &[], STAY, first),
        ("friend", friend, &[], STAY, first),
        ("other-file", including, &files, STAY, beside),
    ];
    for (name, main, extra, policy, line) in programs {
        let run = ladders(name, &main, extra, policy);
        assert_eq!((run.code, run.stop()), (9, "refusal_free"), "{name}: {:?}", run.summary);
        assert!(rows(&run.summary, "refutations").is_empty(), "{name}: {:?}", run.summary);
        assert!(run.patch.contains(line), "{name}: {}", run.patch);
        run.sides_agree();
    }
}

/// A kept body changes with the length of its own name, which holds the
/// moved argument. Each function it names is the same one.
#[test]
fn wp578_a_changed_body_with_the_same_names_is_not_refuted() {
    let call = "template <class T> int call(T x) { \
                return f(x) + (sizeof(__PRETTY_FUNCTION__) > 1); }";
    let run = ladders("same-names", &(legacy(&[A, F, call]) + MAIN), &[], "stay legacy::call\n");
    assert_eq!((run.code, run.stop()), (5, "refusal_free"), "{:?}", run.summary);
    assert!(rows(&run.summary, "refutations").is_empty(), "{:?}", run.summary);
    assert!(run.patch.contains("+namespace acme { struct A {}; }"), "{}", run.patch);
    let [round] = rows(&run.summary, "rounds") else { unreachable!() };
    let gate = get_field(round, "publication").unwrap();
    assert_eq!(get_u64(gate, "unverified"), Some(1), "the row is there: {gate:?}");
}

/// The kept uses lose `name` when it moves, and it takes a pin.
fn loses(tag: &str, texts: &[&str], main: &str, policy: &str, name: &str) {
    let run = ladders(tag, &(legacy(texts) + main), &[], policy);
    assert_eq!(run.code, 9, "{tag}");
    assert_eq!(callees(&run), [name], "{tag}: {:?}", run.summary);
    assert!(["refusal_free", "base_verified"].contains(&run.stop()), "{tag}");
}

#[test]
fn wp578_a_lost_function_or_operator() {
    let plus = "legacy::operator+(legacy::A, int)";
    let (add, late) = (
        "template <class T> int call(T x) { return x + 1; }",
        "inline int operator+(A, int) { return 9; }",
    );
    loses("redeclared", &[A, F, CALL, "inline int f(A);", LATE], MAIN, STAY, LATE_NAME);
    loses("internal", &[A, F, CALL, "static int f(A) { return 9; }"], MAIN, STAY, LATE_NAME);
    let any = "template <class T> int operator+(T, int) { return 4; }";
    loses("operator", &[A, any, add, late], MAIN, STAY, plus);
    // The image uses the conversion and a built-in operator.
    let converts = "struct A { operator int() const { return 3; } };";
    loses("built-in", &[converts, add, late], MAIN, STAY, plus);
}

#[test]
fn wp578_a_lost_name_in_a_part_of_an_entity() {
    let argument = "template <class T> int call(T, int r = f(T{})) { return r; }";
    loses("default-argument", &[A, F, argument, LATE], MAIN, STAY, LATE_NAME);
    let lambda = "template <class T> int call(T x) { auto g = [&] { return f(x); }; return g(); }";
    loses("lambda", &[A, F, lambda, LATE], MAIN, STAY, LATE_NAME);
    let policy = "stay legacy::Box\nstay legacy::A\n";
    let made = "int main() { return legacy::Box<legacy::A>{}.v; }\n";
    let calls = "int main() { return legacy::Box<legacy::A>{}.call({}); }\n";
    for (tag, member, main) in [
        ("member", "int call(T x) { return f(x); }", calls),
        ("member-initializer", "int v = f(T{});", made),
        ("constructor", "int v; Box() : v(f(T{})) {}", made),
    ] {
        let class = format!("template <class T> struct Box {{ {member} }};");
        loses(tag, &[A, F, &class, LATE], main, policy, LATE_NAME);
    }
}

/// The first difference of these bodies is a type or a value.
#[test]
fn wp578_a_lost_name_behind_another_difference() {
    let quiet = "inline int f(A) noexcept { return 9; }";
    for (tag, body, late) in [
        ("sizeof", "return sizeof(f(x)) == 1 ? 9 : 4;", "inline char f(A) { return 9; }"),
        ("noexcept", "return noexcept(f(x)) ? 9 : 4;", quiet),
        ("discarded", "if constexpr (noexcept(f(x))) return 9; else return 4;", quiet),
    ] {
        let call = format!("template <class T> int call(T x) {{ {body} }}");
        loses(tag, &[A, F, &call, late], MAIN, STAY, LATE_NAME);
    }
}

/// Only an operand unit or a concept has the name.
#[test]
fn wp578_a_lost_name_in_an_unevaluated_operand() {
    let sized = "inline char f(A) { return 9; }";
    let made = "template <class T> int call(T x) { \
                decltype(f(x)) r = 0; return sizeof(r) == 1 ? 9 : 4; }";
    loses("decltype", &[A, F, made, sized], MAIN, STAY, LATE_NAME);
    let pointer = "template <class T> int f(T*) { return 4; }";
    let asks = "template <class T> int call(T x) { \
                if constexpr (requires { f(x); }) return 9; else return 4; }";
    loses("requires", &[A, pointer, asks, LATE], MAIN, STAY, LATE_NAME);
    let has = "template <class T> concept Has = requires(T t) { f(t); };";
    let call = "template <class T> int call(T) { return Has<T> ? 9 : 4; }";
    let policy = format!("{STAY}stay legacy::Has\n");
    loses("concept", &[A, pointer, has, call, LATE], MAIN, &policy, LATE_NAME);
}

/// A specialization moves with its template, unless the source writes it.
#[test]
fn wp578_a_lost_specialization() {
    let of_w = [
        "template <class T> struct W {};",
        F,
        CALL,
        "template <class T> int f(W<T>) { return 9; }",
    ];
    let main = "int main() { return legacy::call(legacy::W<int>{}); }\n";
    let policy = "stay legacy::call\nstay legacy::W\n";
    loses("template", &of_w, main, policy, "legacy::f<int>(legacy::W<int>)");
    let written = "template <class T> int f(T*) { return 1; } template <> int f(A*) { return 9; }";
    let main = "int main() { legacy::A a; return legacy::call(&a); }\n";
    loses("written", &[A, F, CALL, written], main, STAY, "legacy::f<legacy::A>(legacy::A *)");
}

/// Several calls, instances, names and readers. What no kept call loses
/// still moves.
#[test]
fn wp578_only_the_lost_overloads_stay() {
    let b = "struct B {};";
    let stay_b = "stay legacy::call\nstay legacy::A\nstay legacy::B\n";
    let both = "int main() { return legacy::call(legacy::A{}) + legacy::call(legacy::B{}); }\n";
    // One instance of two changes.
    let run = ladders("one-instance", &(legacy(&[A, b, F, CALL, LATE]) + both), &[], stay_b);
    assert_eq!((run.code, run.stop()), (13, "refusal_free"));
    assert_eq!(callees(&run), [LATE_NAME]);
    // Each instance loses its own overload.
    let of_b = "inline int f(B) { return 7; }";
    let texts = [A, b, F, CALL, LATE, of_b];
    let run = ladders("two-instances", &(legacy(&texts) + both), &[], stay_b);
    assert_eq!((run.code, run.stop()), (16, "refusal_free"));
    assert_eq!(callees(&run).len(), 2, "{:?}", run.summary);
    // One call loses two names. The overload of another call moves.
    let (g, g_late) =
        ("template <class T> int g(T) { return 1; }", "inline int g(A) { return 2; }");
    let two = "template <class T> int call(T x) { return f(x) + g(x); }";
    let spare = "inline int spare() { return 3; }";
    let main = "int main() { return legacy::call(legacy::A{}) + legacy::spare(); }\n";
    let texts = [A, F, g, two, LATE, g_late, spare];
    let run = ladders("two-names", &(legacy(&texts) + main), &[], STAY);
    assert_eq!((run.code, run.stop()), (14, "refusal_free"));
    assert_eq!(callees(&run).len(), 2, "{:?}", run.summary);
    assert!(run.patch.contains("+namespace acme { inline int spare()"), "{}", run.patch);
    // Two readers of the header, one without the changed instance.
    let header = format!("#pragma once\n{}", legacy(&[A, F, CALL, LATE]));
    let other = "namespace legacy { inline int lone() { return 0; } }\n\
                 int other() { return legacy::lone(); }\n";
    let main = "#include \"a.h\"\nint other();\n\
                int main() { return legacy::call(legacy::A{}) + other(); }\n";
    let run = ladders("two-readers", main, &[("a.h", &header), ("n.cpp", other)], STAY);
    assert_eq!((run.code, run.stop()), (9, "refusal_free"));
    assert_eq!(callees(&run), [LATE_NAME]);
    assert!(run.patch.contains("+namespace acme { inline int lone()"), "{}", run.patch);
}

/// More changed bodies than a report places. Those with the same names
/// refute nothing, and the one that lost an overload is still found.
#[test]
fn wp578_a_changed_name_among_many_changed_bodies() {
    let sum = "template <class T, int N> int sum(T x) { \
               int r = sizeof(__PRETTY_FUNCTION__) > 1; \
               if constexpr (N > 0) r = sum<T, N - 1>(x); return r; }";
    let texts = [A, "struct B {};", F, CALL, sum, LATE];
    let main = legacy(&texts)
        + "int main() { return legacy::call(legacy::A{}) + legacy::sum<legacy::B, 400>({}); }\n";
    let run = ladders("many", &main, &[], &format!("{STAY}stay legacy::sum\n"));
    assert_eq!((run.code, run.stop()), (10, "refusal_free"), "{:?}", run.summary);
    assert_eq!(callees(&run), [LATE_NAME]);
    assert!(run.patch.contains("+namespace acme { struct B {}; }"), "{}", run.patch);
}

/// The destination has an overload of its own. When the argument moves, the
/// call finds that one beside its old callee, which stays: no mover is named
/// before or after, so the reader is taken back whole.
#[test]
fn wp578_an_overload_of_the_destination() {
    let main = format!(
        "namespace acme {{ template <class T> int f(T*) {{ return 4; }} }}\n{}\
         int main() {{ legacy::A a; return legacy::call(&a); }}\n",
        legacy(&[A, "template <class T> int f(T) { return 9; }", CALL])
    );
    for (name, policy, lost) in [
        ("destination", "stay legacy::call\nstay legacy::f\n", None),
        ("destination-moved", "stay legacy::call\n", Some("legacy::f<legacy::A *>(legacy::A *)")),
    ] {
        let run = ladders(name, &main, &[], policy);
        assert_eq!((run.code, run.stop()), (9, "base_verified"), "{name}: {:?}", run.summary);
        assert_eq!(callees(&run), Vec::from_iter(lost), "{name}");
        assert!(run.patch.is_empty() && run.side("movers").is_empty(), "{name}");
    }
}

/// Another specialization of a template that stays is another function,
/// though it does the same here. The run gives up the move, and ends.
#[test]
fn wp578_another_specialization_of_a_stayer() {
    let texts = [
        A,
        F,
        "template <int N> int g(int r) { return r; }",
        "template <class T> int call(T x) { return g<sizeof(__PRETTY_FUNCTION__)>(f(x)); }",
    ];
    let main = legacy(&texts) + MAIN;
    let run = ladders("length", &main, &[], "stay legacy::call\nstay legacy::g\n");
    assert_eq!((run.code, run.stop()), (4, "base_verified"), "{:?}", run.summary);
    assert!(run.patch.is_empty() && callees(&run).is_empty());
}
