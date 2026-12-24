//! Probe: a body of a variable that runs before `main`, instantiated in one
//! image alone, where only a body in no unit names it: a lambda in a constant
//! bound, whose value stays the same.
use super::{
    INIT, MOVED, MOVED_RULE, PRIMARY, STANDARD, accepted, agree, compared, initialised, moved, written,
};

const HEAD: &str = "int out = 1;\n\
    template<int n> struct R { static int x; };\n\
    template<int n> int R<n>::x = (out = n == 1 ? 7 : 50);\n\
    template<int n> constexpr int name() { return &R<n>::x != nullptr ? 7 : 3; }\n";
const ASK: &str = "sizeof(f(target::E{}, 0)) == 1 ? 1 : 2";

#[test]
fn zz_wp611_one_sided_from_a_bound() {
    let lambda = format!("[] {{ return name<({ASK})>(); }}()");
    let discarded = format!(
        "[] {{ if constexpr (({ASK}) == 1) return &R<1>::x != nullptr ? 7 : 3; \
         else return &R<2>::x != nullptr ? 7 : 3; }}()"
    );
    let places = [
        ("namespace", "char b[(#)];\nint g() { return out; }"),
        ("extern", "extern char b[(#)];\nint g() { return out; }"),
        ("member", "struct S { char b[(#)]; };\nint g() { return out + sizeof(S) - 7; }"),
        ("alias", "using A = char[(#)];\nint g() { return out; }"),
        ("typedef", "typedef char A[(#)];\nint g() { return out; }"),
        ("local", "int g() { char b[(#)]; return out + sizeof(b) - 7; }"),
        ("parameter", "void p(char (&)[(#)]);\nint g() { return out; }"),
        ("static-assert", "static_assert((#) == 7);\nint g() { return out; }"),
        ("width", "struct S { int a : (#); };\nint g() { return out; }"),
        ("enumerator", "enum K { a = (#) };\nint g() { return out; }"),
        ("aligned", "struct alignas((#) + 1) S { };\nint g() { return out; }"),
        ("vector", "typedef char K __attribute__((vector_size((#) + 1)));\nint g() { return out; }"),
        ("argument", "template<int> struct T { };\nT<(#)> t;\nint g() { return out; }"),
        ("constexpr", "constexpr int c = (#);\nint g() { return out; }"),
    ];
    let mut bad = Vec::new();
    for (kind, lambda) in [("call", &lambda), ("discarded", &discarded)] {
        for (place, uses) in places {
            for std in ["c++17", "c++20"] {
                if place == "argument" && std == "c++17" {
                    continue;
                }
                let uses = format!("{HEAD}{}", uses.replace('#', lambda));
                let tag = format!("sided-{kind}-{place}");
                let r = std::panic::catch_unwind(|| {
                    (moved(std, &tag, &uses, "f", (7, 50)), moved(std, &tag, &uses, "k", (7, 7)))
                });
                let Ok((wrong, right)) = r else {
                    println!("NOBUILD {std} {tag}");
                    continue;
                };
                let hole = wrong.accepted() || wrong.tier == (1, 1);
                let twin = std::panic::catch_unwind(|| accepted("", &right)).is_ok();
                println!("{} {std} {tag} twin accepted={twin} {:?} {:?}\n   {:?} {:?}", if hole { "HOLE" } else { "refused" }, wrong.verdict, wrong.tier, wrong.findings, wrong.causes);
                if hole {
                    bad.push(format!("{std} {tag}"));
                }
            }
        }
    }
    assert!(bad.is_empty(), "wrong images accepted: {bad:#?}");
}

/// A variable whose initialiser is in the class and whose definition stands
/// outside it, both in source.
#[test]
fn zz_wp611_init_in_class_defined_outside() {
    let forms = [
        (
            "template<> template<class U> struct P$<long>::B<U*, 3> { static const int w = INIT; };\n\
             template<> template<class U> const int P$<long>::B<U*, 3>::w;",
            "P$<long>::B<char*, 3>::w",
        ),
        (
            "template<> template<class U> struct P$<long>::B<U*, 3> { static constexpr int w = INIT; };\n\
             template<> template<class U> constexpr int P$<long>::B<U*, 3>::w;",
            "P$<long>::B<char*, 3>::w",
        ),
        (
            "template<class T> struct O$ { template<class U> struct I; \
             template<> struct I<int> { static const int s = INIT; }; };\n\
             const int O$<char>::I<int>::s;",
            "O$<char>::I<int>::s",
        ),
        (
            "template<class T> struct Q$ { static const int s = INIT; };\n\
             template<class T> const int Q$<T>::s;",
            "Q$<char>::s",
        ),
        (
            "template<class T> struct R$ { template<class U> struct I { static const int s = INIT; }; };\n\
             template<class T> template<class U> const int R$<T>::I<U>::s;",
            "R$<char>::I<int>::s",
        ),
    ];
    for (i, (form, variable)) in forms.into_iter().enumerate() {
        let form = if i < 2 { format!("{PRIMARY}\n{form}") } else { form.to_owned() };
        let text = format!("{}\n{}\n", form.replace('$', "0"), form.replace('$', "1"));
        let text = text + &agree(&[variable.replace('$', "0")]);
        if i < 2 {
            // clang++ 19 does not take the definition outside: verify alone.
            for (tag, function, after) in [("RIGHT", "k", INIT), ("WRONG", "f", INIT), ("WRONG", "k", "9")] {
                let [pre, post] = [("old", INIT), ("target", after)].map(|(name, init)| {
                    let head = MOVED.replace("NAME", name).replace("FUNCTION", function);
                    format!("{head}{}\nint main() {{ return g(); }}\n", text.replace("INIT", init))
                });
                let tag2 = format!("zz-in-class-{i}-{function}-{}", after.len());
                let r = compared(STANDARD, &tag2, MOVED_RULE, &written(&tag2, &pre, &post));
                println!("{tag} {i} {} {:?} {:?}", r.verdict, r.findings, r.causes);
            }
            continue;
        }
        let (right, wrong) = initialised(&format!("zz-in-class-{i}"), &text);
        println!("RIGHT {i} {} {:?} {:?}", right.verdict, right.findings, right.causes);
        for w in &wrong {
            println!("WRONG {i} {} {:?}", w.verdict, w.findings);
        }
    }
}
