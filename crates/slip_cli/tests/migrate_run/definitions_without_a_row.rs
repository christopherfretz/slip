//! KNOWN WRONG in the ordinary mode, not wanted results. After the move the
//! call `f(t, 0)` meets one more candidate and instantiates `g`, so one image
//! alone defines what `g` causes to be defined, or defines it under another
//! name or in another section. The program sees that and returns another
//! value. No row of verify says so, and the ordinary mode publishes the image,
//! at C++17, C++20 and C++23. The site ladders and the judged engine compile
//! it, see that the compiler emits something else, and publish nothing
//! (WP-713). One form has a row and needs no comparison to be refused there.
//!
//! The programs are wrong with Clang 19. GCC 13 and GCC 14 join no such
//! declaration with the definition: there the value stays, or the program does
//! not link before the move either.
use super::super::built::{gcc, with_linker};
use super::super::emitted_ends::refused;
use super::super::wp571_split::migrate_values;
use super::super::wp584_compilers::{code_at, published};
use super::*;

/// A program with the read-only `dep/d.h`. Where `two` is set, a second file
/// defines the function `hook` too, and the program comes before it when they
/// are linked: of two weak definitions the linker takes the first.
struct Program {
    tag: String,
    dep: String,
    main: String,
    two: bool,
    /// Clang's value before the move and after.
    clang: [i32; 2],
    /// That of GCC, where the program links.
    gcc: Option<[i32; 2]>,
    /// What the comparison names.
    names: &'static [&'static str],
}

const HOOK: &str = "__attribute__((weak)) int hook(int) { return 7; }\n";

/// The ordinary mode publishes the program: it rejects no reader and names
/// none as not verified. The two other modes publish nothing.
fn is_published_by_the_ordinary_mode_alone(p: &Program, standards: &[&str]) {
    let second = p.gcc.and_then(|values| Some((values, gcc(&p.tag)?)));
    // `m.cpp` is linked last.
    let (file, main) = if p.two { ("a.cpp", HOOK) } else { ("m.cpp", &p.main[..]) };
    let mut extra = vec![("dep/d.h", &p.dep[..])];
    extra.extend(p.two.then_some(("a.cpp", &p.main[..])));
    for standard in standards {
        for (mode, options) in ALL_MODES {
            let tag = format!("wp609-no-row-{}-{mode}-{standard}", p.tag);
            let (run, values) = migrate_values(standard, &tag, main, &extra, "", options, None);
            let values = values.map(|value| value.0);
            if mode != "ordinary" {
                refused(&tag, &run.summary, &run.patch, options, p.names);
                // Both are of the sources.
                assert_eq!(values, [p.clang[0]; 2], "{tag}");
                continue;
            }
            assert!(!run.patch.is_empty(), "{tag}: nothing is published");
            assert_eq!(values, p.clang, "{tag}");
            let rounds = run.summary.get("rounds").unwrap().as_array().unwrap();
            for gate in rounds.iter().filter_map(|round| round.get("publication")) {
                for key in ["rejected", "published_not_verified"] {
                    let rows = gate.get(key).and_then(Value::as_array).unwrap();
                    assert!(rows.is_empty(), "{tag}: {key} {rows:?}");
                }
            }
            if let Some((expected, compiler)) = &second {
                let mains = [run.root.join("src").join(file), published(&run.root)];
                let values = mains.map(|main| {
                    let mut gcc = with_linker(compiler);
                    if p.two {
                        gcc.arg(run.root.join("src/m.cpp"));
                    }
                    code_at(standard, &run.root, gcc, &main).unwrap()
                });
                assert_eq!(&values, expected, "{tag}: GCC");
            }
        }
    }
}

const FRIEND: &str = "template <class T> struct Set { friend int hook(int) { return 50; } };";
/// Where a declaration at block scope names the friend, always in the body of
/// a template: the front end does not join the two, and an entity that only
/// such a body declares has no unit that could collide with the friend's.
/// `before` is used before the class is instantiated.
const ASKS: [(&str, &str); 6] = [
    ("function", "template <class U> int ask() { @ASK@ }\nint before() { return ask<int>(); }"),
    (
        "member",
        "template <class U> struct K { static int ask() { @ASK@ } };\n\
         int before() { return K<int>::ask(); }",
    ),
    ("generic-lambda", "int before() { auto ask = [](auto) { @ASK@ }; return ask(1); }"),
    ("auto-parameter", "int ask(auto) { @ASK@ }\nint before() { return ask(1); }"),
    (
        "static-initializer",
        "template <class U> struct K { static inline int v = [] { @ASK@ }(); };\n\
         int before() { return K<int>::v; }",
    ),
    (
        "local-class",
        "template <class U> int ask() {\n\
         struct L { static int r() { @ASK@ } }; return L::r(); }\n\
         int before() { return ask<int>(); }",
    ),
];
const WEAK: &str = "extern int hook(int) __attribute__((weak)); return hook ? hook(0) : 7;";

fn friends(goes: bool, two: bool) -> Vec<Program> {
    let ask = if two { "extern int hook(int); return hook(0);" } else { WEAK };
    ASKS.iter()
        .map(|(name, asks)| {
            let entity = format!("{}\n{FRIEND}", asks.replace("@ASK@", ask));
            let dep = CANDIDATE.replace("@ENTITY@", &entity);
            let dep = dep.replace("@USE@", "(void)sizeof(Set<T>)");
            let (dep, main) = if goes {
                let dep = dep.replace("namespace acme", "namespace legacy");
                (dep, format!("{STAYING_CALL}int main() {{ h(legacy::S()); return before(); }}\n"))
            } else {
                let main = "int main() { legacy::h(legacy::S()); return before(); }\n";
                (dep, format!("{CHOSEN}{main}"))
            };
            Program {
                tag: format!(
                    "{name}{}{}",
                    if goes { "-goes" } else { "" },
                    if two { "-two" } else { "" }
                ),
                dep,
                main,
                two,
                clang: if goes { [50, 7] } else { [7, 50] },
                gcc: two.then_some([7, 7]),
                names: &["_Z4hooki"],
            }
        })
        .collect()
}

/// `auto` as a parameter's type is C++20.
fn standards(p: &Program) -> &'static [&'static str] {
    if p.tag.starts_with("auto-parameter") { &STANDARDS[1..] } else { &STANDARDS }
}

/// 7 before and 50 after, with Clang 19. GCC does not link the program.
#[test]
fn known_wrong_a_friend_that_a_templated_body_names_is_published_by_the_ordinary_mode() {
    for p in friends(false, false) {
        is_published_by_the_ordinary_mode_alone(&p, standards(&p));
    }
}

/// Only the image before the move has the friend: 50 before and 7 after.
#[test]
fn known_wrong_a_friend_that_goes_and_a_templated_body_names_is_published_by_the_ordinary_mode() {
    for p in friends(true, false) {
        is_published_by_the_ordinary_mode_alone(&p, standards(&p));
    }
}

/// The same without a weak reference: the other definition is in a second
/// file. This form links with GCC as well.
#[test]
fn known_wrong_a_friend_beside_a_definition_in_another_file_is_published_by_the_ordinary_mode() {
    for p in friends(false, true) {
        is_published_by_the_ordinary_mode_alone(&p, standards(&p));
    }
}

#[test]
fn known_wrong_a_friend_that_goes_beside_a_definition_in_another_file_is_published_by_the_ordinary_mode()
 {
    for p in friends(true, true) {
        is_published_by_the_ordinary_mode_alone(&p, standards(&p));
    }
}

/// The control: outside a template the declaration has a unit, which collides
/// with the friend's. No mode publishes it, and before WP-609 the ordinary mode
/// did, 50 for 7.
#[test]
fn a_friend_that_a_plain_body_names_is_refused_in_every_mode() {
    let entity = format!("int before() {{ {WEAK} }}\n{FRIEND}");
    let dep = CANDIDATE.replace("@ENTITY@", &entity).replace("@USE@", "(void)sizeof(Set<T>)");
    let main = format!("{CHOSEN}int main() {{ legacy::h(legacy::S()); return before(); }}\n");
    for standard in STANDARDS {
        for (mode, options) in ALL_MODES {
            let tag = format!("wp609-no-row-control-{mode}-{standard}");
            let extra = [("dep/d.h", &dep[..])];
            let run = migrate_at(standard, &tag, &main, &extra, "", options, None);
            assert_eq!((run.code, &run.patch[..]), (7, ""), "{tag}");
        }
    }
}

/// The same friend with an array of variable length in its body, which is not
/// recorded completely. This form has a row: the ordinary mode publishes 50 for
/// 7 and names the reader as not verified, the site ladders and the judged
/// engine publish nothing. The same on main before WP-609.
#[test]
fn known_wrong_such_a_friend_that_is_not_recorded_is_published_by_the_ordinary_mode() {
    let entity = format!(
        "template <class U> int ask() {{ {WEAK} }}\nint before() {{ return ask<int>(); }}\n\
         template <class T> struct Set {{ friend int hook(int) {{ {VLA} return 50; }} }};"
    );
    let dep = CANDIDATE.replace("@ENTITY@", &entity).replace("@USE@", "(void)sizeof(Set<T>)");
    let main = format!("{CHOSEN}int main() {{ legacy::h(legacy::S()); return before(); }}\n");
    for standard in STANDARDS {
        for (mode, options) in MODES {
            let end = migrate(&format!("no-row-vla-{mode}"), standard, options, &dep, &main);
            let ordinary = mode == "ordinary";
            assert_eq!(end.exits, (7, ordinary.then_some(50)), "{mode} {standard}");
            if ordinary {
                let named = end.gate.get("published_not_verified").and_then(Value::as_array);
                assert_eq!(named.map(<[_]>::len), Some(1), "{standard}");
            }
        }
        let tag = format!("wp609-no-row-vla-engine-{standard}");
        let run = migrate_at(standard, &tag, &main, &[("dep/d.h", &dep)], "", JUDGED.1, None);
        assert_eq!((run.code, &run.patch[..]), (7, ""), "{tag}");
    }
}

/// A definition that follows takes the assembler label or the section over from
/// a declaration at block scope, where `g` is instantiated before it. Each
/// returns 7 before and 50 after with Clang 19.
#[test]
fn known_wrong_a_label_or_a_section_from_a_templated_body_is_published_by_the_ordinary_mode() {
    let label = "extern \"C\" __attribute__((weak)) int hook;\n@MAIN@return &hook ? hook : 7; }";
    let constant = label.replace(") int hook", ") const int hook");
    let old = "extern \"C\" __attribute__((weak)) int old __asm__(\"_ZN4acme1kE\");\n\
               @MAIN@return &old ? 7 : 50; }";
    let section = "extern char start __asm__(\"__start_zork\") __attribute__((weak));\n\
                   @MAIN@return &start ? 50 : 7; }";
    let fifty = "k = [] { static int n = 50; return n; }();";
    let section_of_k = "extern int k() __attribute__((section(\"zork\")))";
    // A friend declaration comes between the two, so the front end does not
    // join them. Without it the image is refused.
    let befriended = "struct Set { friend int k(); }; int k() { return 50; }";
    let function = "extern \"C\" __attribute__((weak)) int hook();\n\
                    @MAIN@return hook ? hook() : 7; }";
    for (name, declared, defined, main) in [
        ("label", "extern int k __asm__(\"hook\")", "int k = 50;", label),
        (
            "label-const",
            "extern const int k __asm__(\"hook\")",
            "extern const int k = 50;",
            &constant,
        ),
        ("label-dynamic", "extern int k __asm__(\"hook\")", &format!("int {fifty}"), label),
        ("label-dependent", "extern typename I<T>::type k __asm__(\"hook\")", "int k = 50;", label),
        ("label-old-name", "extern int k __asm__(\"hook\")", "int k = 50;", old),
        ("label-friend", "extern int k() __asm__(\"hook\")", befriended, function),
        ("section", section_of_k, "int k() { return 50; }", section),
        ("section-variable", &section_of_k.replace("k()", "k"), "int k = 50;", section),
    ] {
        let int = "template <class T> struct I { using type = int; };";
        let main = main.replace("@MAIN@", "int main() { legacy::e(); ");
        let p = Program {
            tag: name.to_owned(),
            dep: CANDIDATE.replace("@ENTITY@", int).replace("@USE@", declared),
            main: format!(
                "{CHOSEN}namespace legacy {{ inline int e() {{ return f(S(), 0); }} }}\n\
                 namespace acme {{ {defined} }}\n{main}\n"
            ),
            two: false,
            clang: [7, 50],
            // GCC does not compile a section of a variable at block scope.
            gcc: (name != "section-variable").then_some([7, 7]),
            names: &["_ZN4acme1kE"],
        };
        is_published_by_the_ordinary_mode_alone(&p, &STANDARDS);
    }
}
