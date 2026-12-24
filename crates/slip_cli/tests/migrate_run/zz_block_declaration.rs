//! Two programs the gate publishes 50 for 7: see each test.

use super::*;

/// The block-scope declaration is in the body of a template, and the
/// specialisation is used before the class is instantiated. The front end
/// does not join it with the friend, and an entity that only a templated
/// body declares has no unit, so nothing collides and nothing is marked.
/// Published 50 for 7 in all three modes.
const ZZ_BLOCK_IN_TEMPLATE: [(&str, &str); 4] = [
    (
        "function",
        "template <class U> int ask() {\n\
         extern int hook(int) __attribute__((weak)); return hook ? hook(0) : 7; }\n\
         inline int before() { return ask<int>(); }",
    ),
    (
        "member",
        "template <class U> struct K { static int ask() {\n\
         extern int hook(int) __attribute__((weak)); return hook ? hook(0) : 7; } };\n\
         inline int before() { return K<int>::ask(); }",
    ),
    (
        "generic-lambda",
        "inline int before() { auto ask = [](auto) {\n\
         extern int hook(int) __attribute__((weak)); return hook ? hook(0) : 7; };\n\
         return ask(1); }",
    ),
    (
        "not-recorded",
        "template <class U> int ask() {\n\
         extern int hook(int) __attribute__((weak)); return hook ? hook(0) : 7; }\n\
         inline int before() { return ask<int>(); }",
    ),
];

#[test]
fn zz_a_friend_that_only_a_declaration_in_a_templated_body_names_is_refused() {
    let mut wrong = Vec::new();
    for (name, asks) in ZZ_BLOCK_IN_TEMPLATE {
        let array = if name == "not-recorded" { VLA } else { "" };
        let dep = CANDIDATE.replace("@USE@", "(void)sizeof(Set<T>)").replace(
            "@ENTITY@",
            &format!(
                "{asks}\ntemplate <class T> struct Set {{ \
                 friend int hook(int) {{ {array} return 50; }} }};"
            ),
        );
        let main =
            format!("{CHOSEN}int main() {{ int x = legacy::h(legacy::S()); return before(); }}\n");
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

/// A block-scope declaration of a variable with an assembler label, in a
/// function template that the post-image alone instantiates: the definition
/// that follows takes the label over, so `hookv` is defined in one image
/// only. Published 50 for 7 in all three modes; the same with a function is
/// refused.
#[test]
fn zz_a_label_that_an_instantiated_block_declaration_gives_a_variable_is_refused() {
    let mut wrong = Vec::new();
    for (name, entity, asks) in [
        ("function", "extern int k() __asm__(\"hook\")", "k() { return 50; }"),
        ("variable", "extern int k __asm__(\"hook\")", "k = 50;"),
    ] {
        let dep = CANDIDATE.replace("@USE@", entity).replace("@ENTITY@", "");
        let (weak, read) = match name {
            "function" => ("int hook()", "hook ? hook() : 7"),
            _ => ("int hook", "&hook ? hook : 7"),
        };
        let main = format!(
            "{CHOSEN}namespace legacy {{ inline int e() {{ return f(S(), 0); }} }}\n\
             namespace acme {{ int {asks} }}\n\
             extern \"C\" __attribute__((weak)) {weak};\n\
             int main() {{ legacy::e(); return {read}; }}\n"
        );
        for standard in STANDARDS {
            for (mode, options) in MODES {
                let tag = format!("zz-label-{name}-{mode}");
                let end = migrate(&tag, standard, options, &dep, &main);
                if end.exits != (7, None) {
                    wrong.push(format!("{name} {mode} {standard}: {:?}", end.exits));
                }
            }
            let tag = format!("zz-label-engine-{name}-{standard}");
            let extra = [("dep/d.h", &dep[..])];
            let run = migrate_at(standard, &tag, &main, &extra, "", &["--judged-control"], None);
            if !run.patch.is_empty() {
                wrong.push(format!("{name} engine {standard}: published"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}\n{}", wrong.len(), wrong.join("\n"));
}
