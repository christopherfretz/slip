//! Probe: a body of a variable that runs before `main`, instantiated in one
//! image alone, where only a body in no unit names it: a lambda in a constant
//! bound, whose value stays the same.
use super::{accepted, moved};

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
