//! WP-1080, `docs/wp/WP-1080.md`: what the front end's WP-6975 brings to a run that decides by
//! the outcome digest. A member of an unnamed namespace can stay while its named namespace
//! moves, and the reader has a digest.
use super::super::equal_undecided::value;
use super::wp982::{Run, explained, items, published};
use super::wp1061::compilers;
use super::*;

/// The one reader is accepted by an equal digest, and the published `m.cpp` is `image`, byte
/// for byte. The program returns 0 before and after.
fn equal(run: &Run<'_>, image: &str, by: &(Compiler, &str)) {
    let (compiler, standard) = by;
    let ended = run.by(compiler, standard, &ONLY);
    let at = format!("{}, {} at {standard}: {}", run.tag, compiler.name, ended.out);
    published(&ended, compiler, standard, [0, 0]);
    assert_eq!(ended.table("accepted", "equal"), 1, "{at}");
    assert_eq!(ended.count("decided_by_digest"), Some(1), "{at}");
    assert!(ended.reasons().is_empty(), "{at}");
    for (file, text) in [("m.cpp", image), ("dep/dep.h", run.dep)] {
        let tree = ended.ran.root.join("image");
        assert_eq!(fs::read_to_string(tree.join(file)).unwrap(), text, "{file}, {at}");
    }
}

/// The function is in a header that is read-only, so it stays, and the call has its path.
#[test]
fn wp1080_a_call_of_a_read_only_unnamed_function_is_published() {
    let dep = "#pragma once
namespace legacy { namespace { inline int half(int n) { return n / 2; } } }\n";
    let main = "#include \"dep/dep.h\"
namespace legacy { int pick(int n) { return legacy::half(n) + 1; } }
int main() { return legacy::pick(4) - 3; }\n";
    let image = "#include \"dep/dep.h\"
namespace acme { int pick(int n) { return legacy::half(n) + 1; } }
int main() { return acme::pick(4) - 3; }\n";
    let run = Run { tag: "wp1080-read-only", dep, main, policy: "", more: &[] };
    for by in compilers("wp1080_a_call_of_a_read_only_unnamed_function_is_published") {
        equal(&run, image, &by);
    }
}

const TICK: &str = "namespace legacy {
namespace {
extern \"C\" int tick(int);
int twice(int n) { return 2 * tick(n); }
}
int run(int n) { return twice(n) + tick(n); }
}
extern \"C\" int tick(int n) { return n + 1; }
int main() { return legacy::run(1) - 6; }\n";

/// The C function has its definition outside `legacy`. Its declaration moves with the function
/// beside it, and the calls keep their text (WP-1075).
#[test]
fn wp1080_a_c_declaration_moves_with_the_function_beside_it() {
    let image = TICK.replace("legacy", "acme");
    let run = Run { tag: "wp1080-c-moves", dep: "", main: TICK, policy: "", more: &[] };
    for by in compilers("wp1080_a_c_declaration_moves_with_the_function_beside_it") {
        equal(&run, &image, &by);
    }
}

/// The policy keeps the declaration of the C function, and the function beside it moves. Each is
/// in one unnamed namespace of the image, not in both.
#[test]
fn wp1080_a_c_declaration_stays_beside_a_function_that_moves() {
    let policy = "stay legacy::(anonymous namespace)::tick(int)\n";
    let image = "namespace acme {
namespace {
}} namespace legacy { namespace { extern \"C\" int tick(int); }} namespace acme { namespace {
int twice(int n) { return 2 * legacy::tick(n); }
}
int run(int n) { return twice(n) + legacy::tick(n); }
}
extern \"C\" int tick(int n) { return n + 1; }
int main() { return acme::run(1) - 6; }\n";
    let run = Run { tag: "wp1080-c-linkage", dep: "", main: TICK, policy, more: &[] };
    for by in compilers("wp1080_a_c_declaration_stays_beside_a_function_that_moves") {
        equal(&run, image, &by);
    }
}

/// The destination has an unnamed namespace with a function of the same name. A read-only
/// macro writes the call, so no edit can qualify it: it finds the function that stays before,
/// and the one of `acme` where the caller is then. Nothing is published.
#[test]
fn wp1080_a_call_that_finds_the_unnamed_function_of_the_destination_is_refused() {
    let dep = "#pragma once
namespace legacy { namespace { inline int half(int n) { return n / 2; } } }
namespace acme { namespace { inline int half(int n) { return n / 2 + 40; } } }
#define HALF(n) half(n)\n";
    let main = "#include \"dep/dep.h\"
namespace legacy { int pick(int n) { return HALF(n) + 1; } }
int main() { return legacy::pick(4) - 3; }\n";
    let run = Run { tag: "wp1080-another", dep, main, policy: "", more: &[] };
    for (compiler, standard) in
        compilers("wp1080_a_call_that_finds_the_unnamed_function_of_the_destination_is_refused")
    {
        let ended = run.by(&compiler, standard, &ONLY);
        let at = format!("{} at {standard}: {}", compiler.name, ended.out);
        // What the records find is a line of the digest's item (WP-1084).
        assert_eq!(items(&ended), [["proof", "digest_different"]], "{at}");
        assert_eq!(
            explained(&ended),
            [["proof", "Changed"], ["proof", "digest_different"]],
            "{at}"
        );
        let [item] = rows(ended.conflicts.as_ref().unwrap(), "items") else { panic!("{at}") };
        assert!(get_str(item, "message").unwrap().contains("legacy::pick(int)"), "{at}: {item:?}");
        // The source has a digest now, and it is another one.
        assert_eq!(ended.table("refused", "different"), 1, "{at}");
        // Its reason is on the two rows `half`: each is reached on one side only.
        assert_eq!(ended.reasons(), ["LiveOnOneSide"], "{at}");
        // The image that is refused builds, and returns something else.
        let image = ended.ran.root.join("by-hand");
        fs::create_dir_all(image.join("dep")).unwrap();
        fs::write(image.join("dep/dep.h"), dep).unwrap();
        fs::write(image.join("m.cpp"), main.replace("legacy", "acme")).unwrap();
        let values = [&ended.ran.root.join("src"), &image]
            .map(|tree| value(&compiler, standard, tree, "-O0"));
        assert_eq!(values, [0, 40], "{at}");
    }
}
