//! WP-950, `spec/landed/migrate/WP-950.md`: which redefinitions are conflicts, and
//! of whom. The rule, the image and the other declaration have to give one key.
use super::conflict_list::{STANDARDS, entities, items, strings};
use super::look_past::{CLASS, REDEFINED, listed, of, past, run, run_with, seen_past};
use super::*;

/// One header, and a program that includes it first.
fn with(taken: &str, main: &str) -> (String, String) {
    (format!("#pragma once\n{taken}\n"), format!("#include \"dep/neu.h\"\n{main}\n"))
}

fn subjects(item: &Value) -> Vec<&str> {
    entities(item).iter().filter(|e| e[1] == "subject").map(|e| e[0]).collect()
}

fn labels(list: &Value) -> Vec<[&str; 2]> {
    let of = |item| ["class", "label"].map(|key| get_str(item, key).unwrap());
    items(list).iter().map(of).collect()
}

/// The parameter is written by a macro, and its name means another class in the
/// new place. So the function gets the key of one that is there already, which is
/// not the key that the rule gives it.
#[test]
fn wp950_a_name_written_wrong_is_no_collision() {
    let old = "namespace old { struct T { int n; }; }";
    let neu = "namespace neu { struct T { int n; }; inline int f(T) { return 1; } }";
    let program = |own: &str, parameter: &str| {
        format!(
            "{own}\nnamespace old {{ inline int f({parameter} x) {{ return 2; }} }}\n\
             int main() {{ old::T t{{0}}; return old::f(t) - 2; }}"
        )
    };
    let there = format!("#define PARAM T\n{old}\n{neu}");
    let owned = format!("#define PARAM T\n{neu}");
    for standard in STANDARDS {
        for (tag, taken, own) in [("there", &there, ""), ("stays", &owned, old)] {
            let (taken, main) = with(taken, &program(own, "PARAM"));
            let root = test_root(&format!("wp950-wrong-{tag}-{standard}"));
            let policy = if own.is_empty() { "" } else { "stay old::T\n" };
            let files = [("dep/neu.h", &*taken)];
            let (code, _, list, out) = run_with(&root, policy, &main, &files, standard, &[]);
            let list = list.unwrap_or_else(|| panic!("{tag}: {out}"));
            assert_eq!(code, 1, "{tag}: {out}");
            assert_eq!(labels(&list), [["spelling", "gap"]], "{tag}: {list:?}");
            assert_eq!(past(&list), (0, vec![]), "{tag}");
            // It says which key it should have had.
            let keys = get_field(&items(&list)[0], "keys").unwrap();
            let [rule, image] = ["rule", "image"].map(|key| get_str(keys, key).unwrap());
            assert!(rule != image && rule.len() == image.len(), "{keys:?}");
        }
        // Slip writes the name where it is in no macro.
        let (taken, main) = with(&there, &program("", "T"));
        let root = test_root(&format!("wp950-wrong-direct-{standard}"));
        let (code, _, list, out) = run(&root, &main, &[("dep/neu.h", &taken)], standard, &[]);
        assert_eq!((code, list), (0, None), "{out}");
    }
}

/// The same function is in the new place already. Its parameter names a specialization whose
/// argument is the address of a `const` array, and the front end names the type of that array
/// after the first that it evaluates (`docs/requests/KO2-type-in-the-value-of-a-const-array.md`).
/// The image is parsed with `odr_uses`, which evaluates the `int[3]` of `S` first. So is the
/// source that the key of the rule is read from: else the rule gives `h` another key than the
/// image, and the collision is told as a name that Slip wrote wrong (WP-1135, WP-1140).
#[test]
fn wp1140_a_collision_whose_key_has_a_constant_is_a_collision() {
    let parameter = "X<static_cast<const void *>(&t.m)>";
    let taken = format!(
        "struct S {{ int m[3]; }};\n\
         template <class U> int f(U, S *s) {{ const int &n = s->m[1]; return n; }}\n\
         template <auto P> struct X {{}};\n\
         struct T {{ const int m[3]; }};\n\
         extern const T t;\n\
         const T t = {{{{4, 5, 6}}}};\n\
         namespace neu {{ inline int h({parameter}) {{ return 7; }} }}"
    );
    let main = format!(
        "namespace old {{ inline int h({parameter}) {{ return 8; }} }}\n\
         int main() {{ return old::h({{}}) - 8; }}"
    );
    let (taken, main) = with(&taken, &main);
    let root = test_root("wp1140-constant-in-a-key");
    let (list, _) = listed(&root, &main, &[("dep/neu.h", &taken)], "c++20", &[]);
    let [item] = items(&list) else { panic!("{list:?}") };
    assert_eq!((of(item), get_str(item, "label")), (REDEFINED, Some("conflict")), "{list:?}");
    assert_eq!(subjects(item).len(), 1, "{list:?}");
    assert_eq!(get_field(item, "keys"), None, "{list:?}");
}

/// One piece of text can write more than the entity that is refused.
#[test]
fn wp950_the_subject_is_what_the_refused_declaration_declares() {
    let shapes = [
        (
            "typedef",
            "old::T_",
            "namespace neu { struct T_ { int v; }; }",
            "namespace old { typedef struct T_ { int v; } TT; }\n\
             int main() { old::TT t{0}; return t.v; }",
        ),
        (
            "variable",
            "old::T",
            "namespace neu { struct T { int v; }; }",
            "namespace old { struct T { int v; } xT{0}; }\nint main() { return old::xT.v; }",
        ),
        (
            "macro",
            "old::V",
            "namespace neu { struct V { int n; }; }",
            "#define DEF(N, C) struct N { int n; }; inline int C = 0;\n\
             namespace old { DEF(V, countV) }\n\
             int main() { old::V v{0}; return v.n + old::countV; }",
        ),
    ];
    for standard in STANDARDS {
        for (tag, name, taken, main) in shapes {
            let (taken, main) = with(taken, main);
            let root = test_root(&format!("wp950-subject-{tag}-{standard}"));
            let (list, _) = listed(&root, &main, &[("dep/neu.h", &taken)], standard, &[]);
            let two: Vec<_> = items(&list).iter().filter(|item| of(item)[0] == CLASS).collect();
            let [item] = two[..] else { panic!("{tag}: {list:?}") };
            assert_eq!((of(item), subjects(item)), (REDEFINED, vec![name]), "{tag}: {list:?}");
            assert_eq!(past(&list), (1, vec![name]), "{tag}");
        }
    }
}

/// Every expansion of the macro writes its function at one place.
#[test]
fn wp950_two_expansions_of_one_macro_are_two_collisions() {
    let def = "#pragma once\n#define PICK(P) inline int pick(P) { return 1; }\n";
    for standard in STANDARDS {
        for types in [&["char", "int"][..], &["char", "int", "long", "float"]] {
            let all: Vec<_> = types.iter().map(|of| format!("PICK({of})")).collect();
            let all = all.join(" ");
            let taken = format!("#pragma once\nnamespace neu {{ {all} }}\n");
            let main = format!(
                "#include \"def.h\"\n#include \"dep/neu.h\"\nnamespace old {{ {all} }}\n\
                 int main() {{ return old::pick(1) + old::pick('a') - 2; }}\n"
            );
            let files = [("def.h", def), ("dep/neu.h", &*taken)];
            let count = types.len();
            for more in [&["--look-past", "0"][..], &[]] {
                let tag = more.last().unwrap_or(&"all");
                let root = test_root(&format!("wp950-pick-{count}-{tag}-{standard}"));
                let (list, _) = listed(&root, &main, &files, standard, more);
                assert_eq!(labels(&list), vec![[CLASS, "conflict"]; count], "{list:?}");
                let mut named: Vec<_> = items(&list).iter().flat_map(subjects).collect();
                named.sort_unstable();
                named.dedup();
                assert_eq!(named.len(), count, "{list:?}");
                let stays = if more.is_empty() { named } else { Vec::new() };
                let mut stayed = past(&list).1;
                stayed.sort_unstable();
                assert_eq!(stayed, stays, "{list:?}");
            }
        }
    }
}

/// One error is of its own expansion alone, whatever the others of that macro are of.
#[test]
fn wp950_an_error_names_no_collision_of_another_expansion() {
    let def = "#pragma once\n#define DEF(R, P) inline R pick(P) { return 1; }\n";
    let taken = "#pragma once\nnamespace neu { DEF(int, char) DEF(int, int) }\n";
    let main = "#include \"def.h\"\n#include \"dep/neu.h\"\n\
                namespace old { DEF(long, char) DEF(int, int) }\nint main() {}\n";
    for standard in STANDARDS {
        let root = test_root(&format!("wp950-own-{standard}"));
        let (list, _) = listed(&root, main, &[("def.h", def), ("dep/neu.h", taken)], standard, &[]);
        let said: Vec<_> = items(&list).iter().map(|item| (of(item)[1], subjects(item))).collect();
        let returns = ("sema_ovl_diff_return_type", vec!["old::pick(char)"]);
        let redefined = ("sema_redefinition", vec!["old::pick(int)"]);
        assert_eq!(said, [returns, redefined], "{list:?}");
    }
}

/// Two declarations with the name of one argument stand at one place, and in one
/// expansion.
#[test]
fn wp950_one_expansion_that_writes_two_collisions_has_two_items() {
    let def = "#pragma once\n#define DEF(N) inline int N(char) { return 1; } \
               inline int N(int) { return 1; }\n";
    let taken = "#pragma once\nnamespace neu { DEF(pick) }\n";
    let main = "#include \"def.h\"\n#include \"dep/neu.h\"\nnamespace old { DEF(pick) }\n\
                int main() { return old::pick(1) - old::pick('a'); }\n";
    for standard in STANDARDS {
        let root = test_root(&format!("wp950-both-{standard}"));
        let (list, _) = listed(&root, main, &[("def.h", def), ("dep/neu.h", taken)], standard, &[]);
        assert_eq!(labels(&list), [[CLASS, "conflict"]; 2], "{list:?}");
        let mut stayed = past(&list).1;
        stayed.sort_unstable();
        assert_eq!(stayed, ["old::pick(char)", "old::pick(int)"], "{list:?}");
    }
}

/// The front end makes no declaration of what it refuses here, or none with a name
/// that the program has. So no record shows two declarations of one key.
fn limit(tag: &str, taken: &str, main: &str, standards: &[&str]) {
    for standard in standards {
        let (taken, main) = with(taken, main);
        let root = test_root(&format!("wp950-limit-{tag}-{standard}"));
        let (list, _) = listed(&root, &main, &[("dep/neu.h", &taken)], standard, &[]);
        assert!(!items(&list).is_empty());
        for [class, label] in labels(&list) {
            assert!(["spelling", "unattributed"].contains(&class), "{list:?}");
            assert_eq!(label, "gap", "{list:?}");
        }
        assert_eq!(past(&list), (0, vec![]));
    }
}

#[test]
fn limit_wp950_an_explicit_specialisation_shows_no_collision() {
    let both = "{ template <class X> struct C; template <> struct C<int> { int v; }; }";
    let main = format!("namespace old {both}\nint main() {{ old::C<int> c{{0}}; return c.v; }}");
    limit("explicit", &format!("namespace neu {both}"), &main, &STANDARDS);
}

#[test]
fn limit_wp950_a_partial_specialisation_shows_no_collision() {
    let both = "{ template <class X> struct C; template <class X> struct C<X*> { int v; }; }";
    let main = format!("namespace old {both}\nint main() {{ old::C<int*> c{{0}}; return c.v; }}");
    limit("partial", &format!("namespace neu {both}"), &main, &STANDARDS);
}

#[test]
fn limit_wp950_a_concept_shows_no_collision() {
    let both = "{ template <class X> concept K = true; }";
    let main = format!("namespace old {both}\nint main() {{ return old::K<int> ? 0 : 1; }}");
    limit("concept", &format!("namespace neu {both}"), &main, &["c++23"]);
}

#[test]
fn limit_wp950_a_pasted_name_shows_no_collision() {
    let taken = "#define MK(n) struct Impl_##n { int v; };\nnamespace neu { MK(T) }";
    let main = "namespace old { MK(T) }\nint main() { old::Impl_T t{0}; return t.v; }";
    limit("paste", taken, main, &STANDARDS);
}

const ONE: &str = "namespace neu { struct T { int v; }; }";

/// A run in passes writes the plan of each one, and none of them may be such a plan.
#[test]
fn wp950_a_run_in_passes_does_not_look_past() {
    let (taken, main) = with(
        "namespace neu { struct T { int v; }; }",
        "namespace old { struct T {}; struct V { int v; }; }\n\
         int main() { old::T t; old::V v{0}; (void)t; return v.v; }",
    );
    for standard in STANDARDS {
        let root = test_root(&format!("wp950-passes-{standard}"));
        let more = ["--passes", "2"];
        let (code, _, list, out) = run(&root, &main, &[("dep/neu.h", &taken)], standard, &more);
        let list = list.unwrap_or_else(|| panic!("{out}"));
        assert_eq!((code, past(&list)), (1, (0, vec![])), "{out}");
    }
}

/// The fold sees the two in two readers, and a third one is refused for them. That
/// is one cause.
#[test]
fn wp950_a_merge_and_a_redefinition_of_one_mover_are_one_item() {
    let (taken, main) = with(ONE, "#include \"own.h\"\nint main() { old::T t{0}; return t.v; }");
    let files = [
        ("dep/neu.h", &*taken),
        ("own.h", "#pragma once\nnamespace old { struct T { int v; }; }\n"),
        ("a.cpp", "#include \"own.h\"\nint a() { return old::T{1}.v; }\n"),
        ("b.cpp", "#include \"dep/neu.h\"\nint b() { return neu::T{0}.v; }\n"),
    ];
    for standard in STANDARDS {
        let root = test_root(&format!("wp950-merge-{standard}"));
        let (list, _) = listed(&root, &main, &files, standard, &[]);
        let [item] = items(&list) else { panic!("{list:?}") };
        assert_eq!((of(item), subjects(item)), (REDEFINED, vec!["old::T"]));
    }
}

/// `extern "C++"` is a scope of the text alone.
#[test]
fn wp950_a_linkage_specification_hides_no_collision() {
    let (taken, main) = with(
        ONE,
        "namespace old { extern \"C++\" { struct T {}; } }\nint main() { old::T t; (void)t; }",
    );
    for standard in STANDARDS {
        let root = test_root(&format!("wp950-linkage-{standard}"));
        let (list, _) = listed(&root, &main, &[("dep/neu.h", &taken)], standard, &[]);
        let found = items(&list).iter().filter(|item| of(item)[0] == CLASS).count();
        assert_eq!(found, 1, "{list:?}");
        assert_eq!(strings(get_field(&list, "look_past").unwrap(), "stays"), ["old::T"]);
    }
}

/// Once `S` stays, its opening would be split, and the table before it forbids
/// that: `V`, which another opening declares, stays too. The plan for it keeps `T`
/// back as well, so what the collisions hide is seen.
#[test]
fn wp950_what_an_opening_keeps_back_stays_beside_the_collision() {
    let main = "#include \"dep/neu.h\"\n#include \"v.h\"\nenum class Kind {\n\
                #define HANDLE_VALUE(Name) Name##Val,\n#include \"table.def\"\n};\n\
                namespace old { struct S {}; struct V { int v; }; }\n\
                namespace old { struct T {}; }\n\
                namespace old { inline int pick(unsigned char) { return 2; } }\n\
                int main() { old::S s; (void)s; old::T t; (void)t; old::V v{0}; char c = 0;\n\
                return old::pick(c) - 2 + v.v; }\n";
    let taken = "#pragma once\nnamespace neu { struct S { int v; }; struct T { int v; }; \
                 inline int pick(char) { return 1; } }\n";
    let v = "#pragma once\nnamespace old { struct V; }\n";
    let files = [("table.def", refused_openings::TABLE), ("v.h", v), ("dep/neu.h", taken)];
    for standard in STANDARDS {
        let root = test_root(&format!("wp950-opening-{standard}"));
        let (list, _) = listed(&root, main, &files, standard, &[]);
        // The second error of a reader can be a consequence of the first.
        let [s, pick, t] = items(&list) else { panic!("{list:?}") };
        assert_eq!([of(s), of(t)], [REDEFINED; 2]);
        assert_eq!(seen_past(pick).len(), 2);
        assert_eq!(get_str(pick, "class"), Some("collision/binding"));
        assert_eq!(past(&list), (1, vec!["old::S", "old::T"]));

        // `V` stays only in that plan, so nothing is said of its opening (WP-980 §1). If
        // `S` is declared to stay, the plan that is proposed keeps `V` back.
        let root = test_root(&format!("wp980-past-{standard}"));
        let (code, summary, list, out) =
            run_with(&root, "stay old::S\n", main, &files, standard, &[]);
        assert_eq!((code, get_u64(&summary, "openings_not_written")), (1, Some(1)), "{out}");
        let list = list.unwrap();
        let mut gaps =
            items(&list).iter().filter(|i| get_str(i, "kind") == Some("opening_not_written"));
        assert_eq!(entities(gaps.next().unwrap()), [["old::V", "subject", "stays"]]);
        assert!(gaps.next().is_none(), "{list:?}");
    }
}
