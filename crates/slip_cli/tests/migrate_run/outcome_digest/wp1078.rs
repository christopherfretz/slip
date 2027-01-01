//! WP-1078, `docs/wp/WP-1078.md`: what the front end's WP-6962 brings to a run that decides by
//! the outcome digest. An unnamed class is keyed by the first variable of its declaration.
use super::wp982::{Run, published};
use super::wp1061::compilers;
use super::*;

/// The variable and its unnamed class are one entity of the source, and both move: the image
/// has the whole declaration in `acme`, and nothing of it in `legacy`.
#[test]
fn wp1078_a_constant_of_an_unnamed_class_moves_with_its_class() {
    let main = "namespace legacy {
const struct { int a; } DATA[] = {{1}};
int first() { return DATA[0].a; }
}
int main() { return legacy::first() - 1; }\n";
    let image = "namespace acme {
const struct { int a; } DATA[] = {{1}};
int first() { return DATA[0].a; }
}
int main() { return acme::first() - 1; }\n";
    let run = Run { tag: "wp1078-data", dep: "", main, policy: "", more: &[] };
    for (compiler, standard) in
        compilers("wp1078_a_constant_of_an_unnamed_class_moves_with_its_class")
    {
        let ended = run.by(&compiler, standard, &ONLY);
        let at = format!("{} at {standard}: {}", compiler.name, ended.out);
        published(&ended, &compiler, standard, [0, 0]);
        assert_eq!(ended.table("accepted", "equal"), 1, "{at}");
        assert_eq!(ended.count("decided_by_digest"), Some(1), "{at}");
        assert!(ended.reasons().is_empty(), "{at}");
        let tree = ended.ran.root.join("image");
        assert_eq!(fs::read_to_string(tree.join("m.cpp")).unwrap(), image, "{at}");
    }
}
