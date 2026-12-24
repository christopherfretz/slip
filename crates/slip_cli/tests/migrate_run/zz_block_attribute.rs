//! Two shapes of definitions of one image. See each test.

use super::*;

/// `g` declares `zk` at block scope with an attribute, and a friend
/// declaration comes between that and the definition at namespace scope. The
/// front end does not join the definition with the block-scope declaration.
/// Clang does, so the definition has the attribute where `g` is instantiated.
/// Published 50 for 7 in all three modes; main refuses the image with the
/// site ladders and in the judged engine.
#[test]
fn zz_an_attribute_of_a_block_scope_declaration_before_a_friend_is_refused() {
    const RUNS: &str = "int main() { legacy::e(); return n; }";
    const STOPS: &str = "int main() { legacy::e(); return 7; }";
    let mut wrong = Vec::new();
    for (name, entity, attribute, rest) in [
        (
            "friend",
            "",
            "constructor",
            format!(
                "int n = 7; namespace acme {{ struct Set {{ friend void zk(); }}; void zk() {{ n = 50; }} }}\n{RUNS}"
            ),
        ),
        (
            "friend-definition",
            "",
            "constructor",
            format!(
                "int n = 7; namespace acme {{ struct Set {{ friend void zk() {{ n = 50; }} }}; }}\n{RUNS}"
            ),
        ),
        (
            "destructor",
            "extern \"C\" void _exit(int);",
            "destructor",
            format!(
                "namespace acme {{ struct Set {{ friend void zk(); }}; void zk() {{ _exit(50); }} }}\n{STOPS}"
            ),
        ),
    ] {
        let dep = CANDIDATE
            .replace("@USE@", &format!("extern void zk() __attribute__(({attribute}))"))
            .replace("@ENTITY@", entity);
        let main = format!(
            "{CHOSEN}namespace legacy {{ inline int e() {{ return f(S(), 0); }} }}\n{rest}\n"
        );
        for standard in STANDARDS {
            for (mode, options) in MODES {
                let end = migrate(&format!("zz-{name}-{mode}"), standard, options, &dep, &main);
                if end.exits != (7, None) {
                    wrong.push(format!("{name} {mode} {standard}: {:?}", end.exits));
                }
            }
            let tag = format!("zz-engine-{name}-{standard}");
            let extra = [("dep/d.h", &dep[..])];
            let run = migrate_at(standard, &tag, &main, &extra, "", &["--judged-control"], None);
            if !run.patch.is_empty() {
                wrong.push(format!("{name} engine {standard}: published"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}\n{}", wrong.len(), wrong.join("\n"));
}

/// A friend that only a block-scope declaration in a templated body names,
/// with an array of variable length in its body. The ordinary mode publishes
/// 50 for 7, and names the reader as not verified; the two other modes refuse.
#[test]
fn zz_known_wrong_such_a_friend_that_is_not_recorded_is_published_by_the_ordinary_mode() {
    let entity = format!(
        "template <class U> int ask() {{ extern int hook(int) __attribute__((weak)); \
         return hook ? hook(0) : 7; }}\ninline int before() {{ return ask<int>(); }}\n\
         template <class T> struct Set {{ friend int hook(int) {{ {VLA} return 50; }} }};"
    );
    let dep = CANDIDATE.replace("@USE@", "(void)sizeof(Set<T>)").replace("@ENTITY@", &entity);
    let main =
        format!("{CHOSEN}int main() {{ int x = legacy::h(legacy::S()); return before(); }}\n");
    for standard in STANDARDS {
        for (mode, options) in MODES {
            let end = migrate(&format!("zz-vla-{mode}"), standard, options, &dep, &main);
            let after = (mode == "ordinary").then_some(50);
            assert_eq!(end.exits, (7, after), "{mode} {standard}");
        }
        let extra = [("dep/d.h", &dep[..])];
        let tag = format!("zz-vla-engine-{standard}");
        let run = migrate_at(standard, &tag, &main, &extra, "", &["--judged-control"], None);
        assert!(run.patch.is_empty(), "engine {standard}");
    }
}
