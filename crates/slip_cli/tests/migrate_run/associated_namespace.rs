//! A dependency opens the destination of the move, and a failed substitution
//! looks something up with a class of the source namespace. The namespace of
//! that class is written from the class, not from its own view
//! (`spec/digest.md` §2.5), so the loops publish what they refused before.
//! `verify::associated_namespace_view` has the other shapes.
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::report;
use super::wp584_comparisons::verified;
use super::wp584_compilers::{code_at, gcc, published, with_linker};
use super::*;

const CHECK: &str = "template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(LOOKUP)>::type> \
{ static constexpr int v = 9; };
";
const MAIN: &str = "#include \"dep/dep.h\"
namespace legacy { struct E { int v; }; }
int main() { return X<legacy::E>::v; }
";
const CONCEPT: &str = "template <class T> concept C = requires (T t) { t == t; };
template <class T> struct X { static constexpr int v = C<T> ? 9 : 7; };
";

/// The ladders and the engine publish the first four. A candidate of the
/// destination that does not fit is a difference, though this one shows in
/// nothing, and the row of a check of a concept has no account.
#[test]
fn a_destination_that_a_dependency_opens_does_not_refuse_the_move() {
    let candidates = "namespace acme { struct Q { }; int hit(Q); bool operator==(Q, Q); }\n";
    let mut programs = Vec::new();
    for (lookup, text) in [("call", "hit(T())"), ("comparison", "T() == T()")] {
        let check = CHECK.replace("LOOKUP", text);
        for (what, acme, right) in [
            ("empty", "namespace acme { }\n", true),
            ("both", "namespace legacy { }\nnamespace acme { }\n", true),
            ("candidate", candidates, false),
        ] {
            programs.push((format!("{lookup}-{what}"), format!("{acme}{check}"), right));
        }
    }
    programs.push(("concept".to_owned(), format!("namespace acme {{ }}\n{CONCEPT}"), false));
    for standard in ["c++20", "c++23"] {
        for (name, dep, right) in &programs {
            for (mode, option) in [("engine", "--judged-control"), ("ladders", "--site-ladders")] {
                let at = format!("associated-namespace-{name}-{mode}-{standard}");
                let root = test_root(&at);
                let declared = root.join("declared.decl");
                let options = [option, "--declared", declared.to_str().unwrap()];
                let dep = [("dep/dep.h", dep.as_str())];
                let summary = run_with_standard(&root, "40", MAIN, "", &dep, &options, standard);
                let stop = get_str(&summary, "stop_reason");
                if !right {
                    let refused = if mode == "engine" { "rejected" } else { "reader_not_accepted" };
                    assert_eq!(stop, Some(refused), "{at}");
                    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
                    assert!(patch.is_empty(), "{at}: {patch}");
                    continue;
                }
                assert_eq!(stop, Some("refusal_free"), "{at}");
                if mode == "engine" {
                    let control = report(&summary).get("judged_control").unwrap();
                    assert_eq!(get_str(control, "stop"), Some("published"), "{at}: {control:?}");
                }
                let image = published(&root);
                verified(&at, &root, &declared, &image);
                for main in [&root.join("src/m.cpp"), &image] {
                    let mut compilers = vec![oracle::oracle().link()];
                    compilers.extend(gcc().map(|gcc| with_linker(&gcc)));
                    for compiler in compilers {
                        assert_eq!(code_at(standard, &root, compiler, main), Some(7), "{at}");
                    }
                }
            }
        }
    }
}
