//! WP-903 (`docs/wp/WP-903.md`): what a friend that redeclares a function of an earlier block
//! scope (Kiln WP-5751) changes for a run.
use super::emitted_images::{clang, compiled_by, gccs};
use super::one_pass::by_digest;
use super::wp438_judge::run_switched;
use super::wp584_compilers::code_at;
use super::*;

const MODES: [&str; 2] = ["--site-ladders", "--judged-control"];
/// Two bodies that are instantiated where they are used, before the friend.
const LAMBDA: &str = "inline int ask() {\n\
    auto a = [](auto) { extern int hook(int); return hook(0); }; return a(1); }\n";
const DEDUCED: &str = "template <class U> auto body() { extern int hook(int); return hook(0); }\n\
    inline int ask() { return body<int>(); }\n";
const FRIEND: &str = "struct Set { friend int hook(int) { return 50; } };\n";
const FRIEND_FIRST: &str = "struct Set { friend int hook(int); };\nint hook(int) { return 50; }\n";

/// A limit since the pin of WP-903. The friend joins the declaration in the instantiated body,
/// so that is the first declaration of `hook`. It is instantiated from a pattern and has no
/// template link, and the relocation refuses such a function if the unit defines it
/// (`kiln/explicit-inst`), as it did before where a declaration at namespace scope follows and
/// no friend. Nothing is published. At the pin before, all of these were, and the image is
/// right: every compiler gives 50.
#[test]
fn wp903_known_loss_a_friend_after_an_instantiated_block_declaration_is_refused() {
    let _judge = by_digest();
    let databases: Vec<_> = gccs("a friend after a block-scope declaration in a generic body")
        .into_iter()
        .chain([clang()])
        .collect();
    for (name, moved, outside, hook) in [
        ("lambda", format!("{LAMBDA}{FRIEND}"), String::new(), "legacy::hook(int)"),
        ("deduced", format!("{DEDUCED}{FRIEND}"), String::new(), "legacy::hook(int)"),
        ("defined-later", format!("{LAMBDA}{FRIEND_FIRST}"), String::new(), "legacy::hook(int)"),
        (
            "outside",
            "inline int g() { return ask(); }\n".to_owned(),
            format!("{LAMBDA}{FRIEND}"),
            "hook(int)",
        ),
    ] {
        let read = if outside.is_empty() { "ask" } else { "g" };
        let of = |namespace: &str| {
            format!(
                "{outside}namespace {namespace} {{\n{moved}}}\n\
                 int main() {{ return {namespace}::{read}(); }}\n"
            )
        };
        for standard in ["c++17", "c++23"] {
            for database in &databases {
                for mode in MODES {
                    let at = format!("wp903-friend-{name}-{}-{standard}{mode}", database.name);
                    let root = test_root(&at);
                    let options = [mode];
                    let (_, said, _) = run_switched(
                        &root,
                        "40",
                        &of("legacy"),
                        "",
                        &[],
                        (&options, standard),
                        |db| compiled_by(db, database.path.to_str().unwrap()),
                        None,
                    );
                    let why = format!("unit_unknown: kiln/explicit-inst: {hook} under --from");
                    assert!(said.contains(&why), "{at}: {said}");
                    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
                    assert_eq!(patch, "", "{at}: {said}");
                    // The right image.
                    let by_hand = root.join("by_hand.cpp");
                    fs::write(&by_hand, of("acme")).unwrap();
                    for file in [root.join("src/m.cpp"), by_hand] {
                        for compiler in &databases {
                            let code = code_at(standard, &root, (compiler.build)(), &file);
                            assert_eq!(code, Some(50), "{at}: {}", compiler.name);
                        }
                    }
                }
            }
        }
    }
}
