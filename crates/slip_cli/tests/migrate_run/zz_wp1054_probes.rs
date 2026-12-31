//! Probes for WP-1054: two programs that pin what the changed code does.
use super::wp571_split::{Run, migrate_limited};
use super::wp636_stays::same_value;

const OPTIONS: [&str; 4] = ["--closed-world", "--judged-control", "--outcome-digest", "only"];
const THERE: (&str, &str) = ("dep/there.h", "#pragma once\nnamespace acme { struct There {}; }\n");

fn published(tag: &str, main: &str, files: &[(&str, &str)], stayers: usize) -> Run {
    let files = [files, &[THERE]].concat();
    let main = format!("#include \"dep/there.h\"\n{main}");
    let tag = format!("wp1054-zz-{tag}");
    let run = migrate_limited("4", &["-std=c++23"], &tag, &main, &files, "", &OPTIONS);
    assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
    assert_eq!(run.side("stayers").len(), stayers, "{tag}: {:?}", run.summary);
    same_value("c++23", &run.root, &run.summary, 3);
    run
}

/// Only the friend line of the specialisation holds `Iter`: it is declared in
/// owned files alone. `Bag` is the read-only header's.
#[test]
fn zz_wp1054_a_specialisation_friend_line_keeps_the_template() {
    let it = "#pragma once\nnamespace legacy {\ntemplate <typename Container> class Iter { friend Container; int at = 3; public: int pub = 3; };\n}\n";
    let bag = "#pragma once\nnamespace legacy { class Bag {}; }\n";
    let main = "#include \"dep/bag.h\"\n#include \"it.h\"\nnamespace legacy { int full() { Iter<Bag> i; return i.pub; } }\nint main() { return legacy::full(); }\n";
    let run = published("tie", main, &[("it.h", it), ("dep/bag.h", bag)], 2);
    assert!(!run.patch.contains("+++ it.h"), "{}", run.patch);
}

/// `friend C<int>;` for a template template parameter `C`.
#[test]
fn zz_wp1054_a_friend_of_a_template_template_parameter_ties_nothing() {
    let it = "#pragma once\nnamespace legacy {\ntemplate<class T> class Box { public: int n=0; };\ntemplate <template<class> class C> class Iter { friend C<int>; public: int at = 3; };\n}\n";
    let main = "#include \"it.h\"\nint main() { legacy::Iter<legacy::Box> i; legacy::Box<int> b; return i.at; }\n";
    published("template-template", main, &[("it.h", it)], 0);
}
