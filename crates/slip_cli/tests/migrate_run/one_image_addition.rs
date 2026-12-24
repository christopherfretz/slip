//! A lost candidate completes `K<int>`, whose friend redeclares a function
//! with something that its other declarations do not say (`spec/verify.md` §4
//! step 3 "Added by an instantiation in one image only", WP-696). No mode
//! publishes the image: the function's own unit changes, a direct finding. The
//! standards are C++17, C++20 and C++23.
use super::one_image_definition::{
    ENGINE, LADDERS, ORDINARY, Program, STANDARDS, compilers, migrate, program, right, runs,
    second, verify_report,
};
use super::wp571_split::migrate_at;
use super::wp584_compilers::published;
use super::*;
use crate::built::{gcc, with_linker};

/// What Clang 19 and what each GCC gives for an image: a value, or no
/// program.
type Values = [Option<i32>; 2];
const SEVEN: Values = [Some(7), Some(7)];

/// The value of `main` with each compiler at optimisation level `level`,
/// `None` where it does not compile.
fn run_each(root: &Path, standard: &str, level: &str, main: &Path) -> Vec<Option<i32>> {
    let value = |mut compiler: std::process::Command| {
        compiler.arg(format!("-std={standard}")).args([level, "-w", "-I"]).arg(root.join("src"));
        let out = compiler
            .arg(main)
            .args(second(root))
            .arg("-o")
            .arg(root.join("prog"))
            .output()
            .unwrap();
        out.status.success().then(|| proc::program(root.join("prog")).status().unwrap().code())?
    };
    // Clang 22 where the machine has it: it does as Clang 19.
    let clang = oracle::find_subject(&["clang++-22"]).map(|clang| with_linker(&clang));
    let values: Vec<_> = compilers().into_iter().map(value).collect();
    if let Some(clang) = clang {
        assert_eq!(value(clang), values[0], "Clang 22");
    }
    values
}

/// `p` has these values before and after the move. `entity` is the function
/// the friend redeclares. `ladders` and `ordinary` are the stops of these
/// modes, `None` where the mode publishes the image.
fn refused(
    p: &Program,
    entity: &str,
    [before, after]: [Values; 2],
    [ladders, ordinary]: [Option<&'static str>; 2],
) {
    for ((mode, options, stop), standard) in runs(after != before) {
        let stop = match mode {
            "ladders" => ladders,
            "ordinary" => ordinary,
            _ => Some(stop),
        };
        let at = format!("one-image-{}-{mode}-{standard}", p.name);
        let (root, summary) = migrate(p, &at, standard, options);
        let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
        let image = if let Some(stop) = stop {
            assert_eq!(get_str(&summary, "stop_reason"), Some(stop), "{at}");
            assert!(patch.is_empty(), "{at}: {patch}");
            let moved = root.join("moved.cpp");
            fs::write(&moved, p.main.replace("legacy", "acme")).unwrap();
            moved
        } else {
            assert!(!patch.is_empty(), "{at}");
            let image = published(&root);
            let report = verify_report(&at, &root, &image);
            assert_eq!(get_str(&report, "verdict"), Some("not_verified"), "{at}");
            let findings = get_field(&report, "findings").unwrap();
            let Some(Value::Array(groups)) = get_field(findings, "groups") else {
                panic!("{at}: {findings:?}")
            };
            let named = |g: &Value| get_str(g, "name") == Some(entity);
            assert!(groups.iter().any(named), "{at}: {groups:?}");
            image
        };
        // The images are the same text in every mode.
        if mode != ENGINE.0 {
            continue;
        }
        for (main, [clang, gcc]) in [(root.join("src/m.cpp"), before), (image, after)] {
            let values = run_each(&root, standard, "-O2", &main);
            assert_eq!(values[0], clang, "{at}: Clang");
            assert!(values[1..].iter().all(|&value| value == gcc), "{at}: {values:?}");
        }
    }
}

/// The publication gate rejects the direct finding and withdraws the edits.
fn wrong(p: &Program, entity: &str, after: Values) {
    refused(p, entity, [SEVEN, after], [Some("base_verified"); 2]);
}

const CONSTRUCTOR: &str = "inline int n = 7;
int probe();
template <class T> struct K { friend __attribute__((constructor)) int probe(); };\n";
/// `probe` counts its calls, and `const` lets a compiler drop one of two.
const PURE: &str = "inline int n = 7;
int probe(int);
template <class T> struct K { friend __attribute__((const)) int probe(int); };\n";
const COUNTED: &str = "__attribute__((noinline)) int probe(int) { n += 1; __asm__ volatile(\"\"); \
return 1; }
int main() { int s = probe(1); s += probe(1); return n == 9 ? 7 : 50 + 0 * s; }\n";
const STARTED: &str = "int probe() { n = 50; return 1; }\nint main() { return n; }\n";
const MAIN: &str = "int main() { return 7; }\n";
const CALL: &str = "int probe() { return 1; }\nint main() { return probe() + 6; }\n";

/// A friend of `K` redeclares what `first` declares.
fn friend(name: &'static str, first: &str, friend: &str, main: &str) -> Program {
    let class = format!("template <class T> struct K {{ friend {friend} }};\n");
    program(name, &format!("{first}\n{class}"), main)
}

#[test]
fn an_attribute_that_the_move_adds_is_not_published() {
    let p = program("added-constructor", CONSTRUCTOR, STARTED);
    wrong(&p, "probe()", [Some(7), Some(50)]);
    let p = program("added-const", PURE, COUNTED);
    wrong(&p, "probe(int)", [Some(7), Some(50)]);
}

/// The declaration at block scope comes before the one in the owned file.
/// With `const` Clang drops one of two calls after the move, GCC does so on
/// both sides.
#[test]
fn an_attribute_that_a_block_scope_declaration_adds_is_not_published() {
    let of = |name, attribute: &str| {
        let dep = format!(
            "inline int n = 7;
template <class T> struct K {{
  template <class U> static auto go() {{ extern {attribute} int probe(int); return 1; }}
  char c[sizeof(go<T>())];
}};\n"
        );
        let main = "int probe(int);
int main() { int s = probe(1); s += probe(1); return n == 9 ? 7 : 50 + 0 * s; }\n";
        let second = "#include \"dep/dep.h\"\nint probe(int) { n += 1; return 1; }\n";
        Program { second: Some(second), ..program(name, &dep, main) }
    };
    let p = of("added-block-const", "__attribute__((const))");
    let values = [[Some(7), Some(50)], [Some(50), Some(50)]];
    refused(&p, "probe(int)", values, [Some("base_verified"); 2]);
    right(&[of("block-plain", "")]);
}

/// The body of a generic lambda declares the function, and only the lost
/// candidate calls the lambda.
#[test]
fn an_attribute_that_a_generic_lambda_adds_is_not_published() {
    let of = |name, attribute: &str, main: &str| {
        let dep = format!(
            "inline int n = 7;
inline constexpr auto l = [](auto) {{ extern {attribute} int probe(int); return 1; }};
template <class T> struct K {{ char c[sizeof(l(T()))]; }};\n"
        );
        program(name, &dep, &format!("int probe(int);\n{main}"))
    };
    let calls = "int main() { int s = probe(1); s += probe(1); return n == 9 ? 7 : 50 + 0 * s; }\n";
    let counted = |name, attribute: &str| {
        let second = "#include \"dep/dep.h\"\nint probe(int) { n += 1; return 1; }\n";
        Program { second: Some(second), ..of(name, attribute, calls) }
    };
    let (seven, clang) = ([Some(7), Some(50)], [Some(50), Some(7)]);
    let base = [Some("base_verified"); 2];
    let p = counted("lambda-const", "__attribute__((const))");
    refused(&p, "probe(int)", [seven, [Some(50); 2]], base);
    // Nothing defines `probe`: a weak one has no address.
    let weak = "__attribute__((weak))";
    let p = of("lambda-weak", weak, "int main() { return &probe ? 7 : 50; }\n");
    refused(&p, "probe(int)", [SEVEN, clang], base);
    // Both images call the lambda, so both have what it adds.
    let mut both = counted("lambda-both", weak);
    both.dep.push_str("constexpr int z = sizeof(l(1));\n");
    right(&[counted("lambda-plain", ""), both]);
}

/// `probe` counts its calls in another file, and `dep` has a declaration of it
/// with `const`.
fn counted_elsewhere(name: &'static str, dep: &str) -> Program {
    let main = "int probe(int);
int main() { int s = probe(1); s += probe(1); return n == 9 ? 7 : 50 + 0 * s; }\n";
    let second = "#include \"dep/dep.h\"\nint probe(int) { n += 1; return 1; }\n";
    Program { second: Some(second), ..program(name, &format!("inline int n = 7;\n{dep}\n"), main) }
}

/// A header whose generic lambda has `body`. Only the lost candidate calls it.
fn lambda(body: &str) -> String {
    format!(
        "inline constexpr auto l = [](auto) {{ {body} return 1; }};
template <class T> struct K {{ char c[sizeof(l(T()))]; }};"
    )
}

/// The function that declares `probe` is inside the body of the generic
/// lambda: a plain lambda, a member function of a local class, a plain lambda
/// in that, or another generic lambda.
#[test]
fn an_attribute_that_a_function_in_a_generic_lambda_adds_is_not_published() {
    let inside = |block: &str| {
        [
            ("lambda-lambda", format!("[] {{ {block} }}();")),
            (
                "lambda-member",
                format!("struct S {{ static int f() {{ {block} return 1; }} }}; S::f();"),
            ),
            (
                "lambda-member-lambda",
                format!(
                    "struct S {{ static int f() {{ [] {{ {block} }}(); return 1; }} }}; S::f();"
                ),
            ),
            ("lambda-generic", format!("[](auto) {{ {block} }}(1);")),
        ]
    };
    let base = [Some("base_verified"); 2];
    let (seven, fifty) = ([Some(7), Some(50)], [Some(50); 2]);
    let block = "extern __attribute__((const)) int probe(int);";
    for (name, body) in inside(block) {
        refused(&counted_elsewhere(name, &lambda(&body)), "probe(int)", [seven, fifty], base);
    }
    // Nothing defines `probe`: a weak one has no address.
    let weak = lambda("[] { extern __attribute__((weak)) int probe(int); }();");
    let main = "int probe(int);\nint main() { return &probe ? 7 : 50; }\n";
    let weak = program("lambda-lambda-weak", &format!("{weak}\n"), main);
    refused(&weak, "probe(int)", [SEVEN, [Some(50), Some(7)]], base);
    // The candidate goes when `legacy` does, and the attribute with it.
    let mut lost =
        counted_elsewhere("lambda-lambda-lost", &lambda(&format!("[] {{ {block} }}();")));
    lost.dep = lost.dep.replace("namespace acme {", "namespace acme { }\nnamespace legacy {");
    refused(&lost, "probe(int)", [fifty, seven], base);
    // No attribute, or both images call the lambda.
    let [plain, ..] = inside("extern int probe(int);").map(|(_, body)| lambda(&body));
    let mut both =
        counted_elsewhere("lambda-lambda-both", &lambda(&format!("[] {{ {block} }}();")));
    both.dep.push_str("constexpr int z = sizeof(l(1));\n");
    both.main = both.main.replace("n == 9 ? 7 : 50", "n == 9 ? 50 : 7");
    right(&[counted_elsewhere("lambda-lambda-plain", &plain), both]);
}

/// Refused by design, value unchanged: each program gives 7 before and after
/// the move with every compiler. The image still has a declaration that says
/// more, and equal values here do not show that the property is harmless.
#[test]
fn an_addition_that_keeps_the_value_is_refused_by_design() {
    let probe = |name, text| friend(name, "int probe();", text, CALL);
    // The body is instantiated for its return type.
    let block = "int probe();
template <class T> struct K {
  template <class U> static auto go() { extern __attribute__((cold)) int probe(); return 1; }
  char c[sizeof(go<T>())];
};\n";
    let nonnull = "int probe(int *p __attribute__((nonnull)));";
    let pointer = "int probe(int *p) { return *p; }\nint main() { int v = 7; return probe(&v); }\n";
    let member = "int S::f() { return 7; }\nint main() { return S().f(); }\n";
    let stop = "void stop() { throw 1; }\nint main() { return 7; }\n";
    let template = "template <class U> int probe(U u) { return u; }
template <class T> struct K { template <class U> friend __attribute__((cold)) int probe(U); };\n";
    for (p, entity) in [
        (probe("keeps-inline", "inline int probe();"), "probe()"),
        (probe("keeps-weak", "__attribute__((weak)) int probe();"), "probe()"),
        (probe("keeps-nodiscard", "__attribute__((warn_unused_result)) int probe();"), "probe()"),
        (program("keeps-block-extern", block, CALL), "probe()"),
        (friend("keeps-nonnull", "int probe(int *);", nonnull, pointer), "probe(int *)"),
        (
            friend(
                "keeps-cold",
                "struct S { int f(); };",
                "__attribute__((cold)) int S::f();",
                member,
            ),
            "S::f()",
        ),
        (
            friend(
                "keeps-noreturn",
                "void stop();",
                "__attribute__((noreturn)) void stop();",
                stop,
            ),
            "stop()",
        ),
        (
            program("keeps-template", template, "int main() { return probe(7); }\n"),
            "template <class> int probe(type-parameter-0-0)",
        ),
    ] {
        wrong(&p, entity, SEVEN);
    }
}

/// Every mode publishes `p`, which has these values before and after at `-O2`.
fn known_wrong(p: &Program, before: Values, after: Values) {
    known_wrong_at(p, &STANDARDS, [None; 2], &[("-O2", before, after)]);
}

/// `p` has these values before and after the move at each optimisation level.
/// `stops` are those of the engine and of the ladders, `None` where the mode
/// publishes the wrong image; the ordinary mode does. A mode that no longer
/// publishes it fails here: the text of the pin is then out of date.
fn known_wrong_at(
    p: &Program,
    standards: &[&'static str],
    [engine, ladders]: [Option<&'static str>; 2],
    levels: &[(&str, Values, Values)],
) {
    for ((mode, options, _), stop) in [(ENGINE, engine), (LADDERS, ladders), (ORDINARY, None)] {
        for &standard in standards {
            let at = format!("one-image-{}-{mode}-{standard}", p.name);
            let (root, summary) = migrate(p, &at, standard, options);
            let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
            let found = get_str(&summary, "stop_reason");
            assert_eq!(
                (found, !patch.is_empty()),
                (Some(stop.unwrap_or("refusal_free")), stop.is_none()),
                "{at}: the pinned stop and whether the known wrong image is published"
            );
            if stop.is_some() {
                continue;
            }
            let image = published(&root);
            for &(level, before, after) in levels {
                for (main, [clang, gcc]) in [(&root.join("src/m.cpp"), before), (&image, after)] {
                    let values = run_each(&root, standard, level, main);
                    assert_eq!(values[0], clang, "{at}: Clang {level}");
                    let equal = values[1..].iter().all(|&value| value == gcc);
                    assert!(equal, "{at}: {level} {values:?}");
                }
            }
        }
    }
}

/// KNOWN WRONG, owner WP-711. The friend names a specialisation, for which
/// the front end makes no redeclaration and records no attribute. Clang
/// merges the attribute into the specialisation, GCC does not.
#[test]
fn an_attribute_added_to_a_specialisation_is_published_and_known_wrong() {
    for (name, friend) in
        [("known-wrong-specialisation", "probe<int>"), ("known-wrong-dependent", "probe<T>")]
    {
        let dep = format!(
            "inline int n = 7;
template <class U> int probe();
template <> int probe<int>();
template <class T> struct K {{ friend __attribute__((constructor)) int {friend}(); }};\n"
        );
        let main = "template <> int probe<int>() { n = 50; return 1; }\nint main() { return n; }\n";
        known_wrong(&program(name, &dep, main), SEVEN, [Some(50), Some(7)]);
    }
}

/// KNOWN WRONG, owner Kiln WP-5751. The front end does not link a friend to an
/// earlier block-scope declaration of the function ([basic.link]/8; pinned in
/// `slip_digest`, `a_friend_after_a_block_scope_declaration_is_not_linked`).
/// `K<int>::go` declares `probe` before `Q<int>` is complete, so the friend of
/// `Q<int>` is another entity, and the unit of neither has what the other
/// says. `probe` counts its calls in a second file, and with `const` a
/// compiler may drop one of two. Clang 19 and 22 read the declarations as one
/// function and change the value, GCC gives 50 on both sides.
#[test]
fn a_block_scope_declaration_before_the_friend_is_published_and_known_wrong() {
    const CONST: &str = "__attribute__((const))";
    let of = |name, friend: &str, block: &str| {
        let dep = format!(
            "inline int n = 7;
template <class T> struct Q {{ friend {friend} int probe(Q); int v; }};
template <class T> struct K {{
  template <class U> static auto go() {{ extern {block} int probe(Q<int>); return 1; }}
  char c[sizeof(go<T>())];
}};\n"
        );
        let main = "int main() { Q<int> q{}; int s = probe(q); s += probe(q); \
return n == 9 ? 7 : 50 + 0 * s; }\n";
        let second = "#include \"dep/dep.h\"\nint probe(Q<int>) { n += 1; return 1; }\n";
        Program { second: Some(second), ..program(name, &dep, main) }
    };
    // The candidate goes when `legacy` does, and the declaration with it.
    let lost = |name, block: &str| {
        let mut p = of(name, "", block);
        p.dep = p.dep.replace("namespace acme {", "namespace acme { }\nnamespace legacy {");
        p
    };
    let (seven, fifty) = ([Some(7), Some(50)], [Some(50), Some(50)]);
    known_wrong(&of("order-const", "", CONST), seven, fifty);
    known_wrong(&of("order-const-friend", CONST, ""), fifty, seven);
    known_wrong(&lost("order-const-lost", CONST), fifty, seven);
    right(&[of("order-plain", "", ""), lost("order-plain-lost", "")]);
}

/// KNOWN WRONG, owner: the front end's redeclaration link, in review there;
/// this test turns at the pin move that brings it. An instantiated body
/// declares `flag`, and the friend that completing `K<int>` makes defines it.
/// The front end does not link the two, so no unit says that the body sees a
/// definition after the move, and `__builtin_constant_p` reads one.
///
/// Values before and after the move. Clang 19 and 22 give 7 and 50 at `-O0`
/// and `-O2` for every form. g++ 13 and 14 do for the generic lambda at `-O2`
/// only, and give 7 and 7 at `-O0` and for the other forms. When the move
/// takes the friend away, Clang gives 7 and 50, and g++ 50 and 50.
#[test]
fn a_friend_that_defines_what_an_instantiated_body_declared_is_published_and_known_wrong() {
    const BODY: &str =
        "{ constexpr int flag(Tag); return __builtin_constant_p(flag(Tag{})) ? 50 : 7; }";
    let of = |name, run: &str| {
        let dep = format!(
            "struct Tag {{ }};\n{run}\n\
             template <class T> struct K {{ friend constexpr int flag(Tag) {{ return 1; }} }};\n"
        );
        program(name, &dep, "int main() { return run(1); }\n")
    };
    let used = "constexpr int y = sizeof(run(1));";
    let function = format!("template <class U> auto run(U) {BODY}\n{used}");
    let clang = [Some(50), Some(7)];
    let every = [("-O0", SEVEN, clang), ("-O2", SEVEN, clang)];
    for (name, run) in [
        ("define-function", function.clone()),
        (
            "define-member",
            format!(
                "template <class U> struct R {{ static auto go() {BODY} }};
constexpr int y = sizeof(R<int>::go());
inline int run(int) {{ return R<int>::go(); }}"
            ),
        ),
        (
            "define-local-class",
            format!(
                "template <class U> auto run(U) {{
  struct L {{ static int go() {BODY} }};
  return L::go();
}}
{used}"
            ),
        ),
    ] {
        known_wrong_at(&of(name, &run), &STANDARDS, [None; 2], &every);
    }
    // C++17 has no such function.
    let p = of("define-abbreviated", &format!("auto run(auto) {BODY}\n{used}"));
    known_wrong_at(&p, &STANDARDS[1..], [None; 2], &every);
    let lambda = format!("inline constexpr auto run = [](auto) {BODY};\n{used}");
    let levels = [("-O0", SEVEN, clang), ("-O2", SEVEN, [Some(50); 2])];
    known_wrong_at(&of("define-lambda", &lambda), &STANDARDS, [None; 2], &levels);
    // The engine and the ladders refuse a function that is no template: two
    // units of one image have the key of `flag`.
    let plain = format!("inline int run(int) {BODY}");
    let stops = [Some("rejected"), Some("reader_not_accepted")];
    known_wrong_at(&of("define-inline", &plain), &STANDARDS, stops, &every);
    // The candidate goes when `legacy` does, and the definition with it.
    let mut lost = of("define-lost", &function.replace("50 : 7", "7 : 50"));
    lost.dep = lost.dep.replace("namespace acme {", "namespace acme { }\nnamespace legacy {");
    let (before, after) = ([Some(7), Some(50)], [Some(50); 2]);
    known_wrong_at(&lost, &STANDARDS, [None; 2], &[("-O0", before, after), ("-O2", before, after)]);
    // The value does not depend on the definition.
    let asks = "__builtin_constant_p(flag(Tag{})) ? 50 : 7";
    right(&[of("define-right", &function.replace(asks, "int(sizeof(flag(Tag{}))) + 3"))]);
}

/// KNOWN WRONG, owner WP-711. A local class in the body of a generic lambda
/// has a friend with `constructor`, and only the lost candidate calls the
/// lambda. The class is a local entity, which has no effective kind of its
/// own, so the friend does not count as made by the lambda's instantiation.
/// g++ 13 and 14 give 7 before and 50 after the move, Clang 19 and 22 give 7
/// on both sides, at `-O2`.
#[test]
fn an_attribute_of_a_friend_in_a_generic_lambda_is_published_and_known_wrong() {
    let of = |name, attribute: &str| {
        let dep = format!(
            "inline int n = 7;
int probe();
inline constexpr auto l = [](auto) {{
  int probe();
  struct S {{ friend {attribute} int probe(); }};
  return 1;
}};
template <class T> struct K {{ char c[sizeof(l(T()))]; }};\n"
        );
        program(name, &dep, STARTED)
    };
    let p = of("lambda-local-friend", "__attribute__((constructor))");
    known_wrong(&p, SEVEN, [Some(7), Some(50)]);
    right(&[of("lambda-local-plain", "")]);
}

/// KNOWN WRONG in the ordinary mode, owner WP-711. A lambda in the initialiser
/// of a variable template, or in a default argument of a function template,
/// declares the function, and only the lost candidate instantiates it. The
/// contexts of the lambda are not the variable or the function, so nothing
/// says that its body is instantiated. The engine and the site ladders refuse
/// the image, but not for the attribute: they refuse it without one too.
#[test]
fn an_attribute_of_a_lambda_in_an_initialiser_is_published_and_known_wrong() {
    let of = |name, attribute: &str, dep: &str| {
        let block = format!("[] {{ extern {attribute} int probe(int); return 1; }}()");
        counted_elsewhere(name, &dep.replace("LAMBDA", &block))
    };
    let variable = "template <class U> inline const auto v = LAMBDA;
template <class T> struct K { char c[sizeof(v<T>)]; };";
    let argument = "template <class U> auto go(U, int = LAMBDA) { return 1; }
template <class T> struct K { char c[sizeof(go(T()))]; };";
    let stops = [Some("rejected"), Some("verify_rejected")];
    let values = [("-O2", [Some(7), Some(50)], [Some(50); 2])];
    for (name, plain, dep) in [
        ("variable-lambda", "variable-lambda-plain", variable),
        ("argument-lambda", "argument-lambda-plain", argument),
    ] {
        let p = of(name, "__attribute__((const))", dep);
        known_wrong_at(&p, &STANDARDS, stops, &values);
        let same = [("-O2", SEVEN, SEVEN)];
        known_wrong_at(&of(plain, "", dep), &STANDARDS, stops, &same);
    }
}

/// KNOWN WRONG, owner WP-711. The row `added` is of functions only: what an
/// instantiated block-scope declaration says of a variable is in no unit. At
/// `-O2` Clang 19 and 22 give 7 before and 50 after the move, g++ 13 and 14
/// give 7 on both sides.
#[test]
fn an_addition_to_a_variable_is_published_and_known_wrong() {
    let of = |name, declaration: &str, main: &str| {
        let dep = format!(
            "template <class T> struct K {{
  template <class U> static auto go() {{ extern {declaration}; return 1; }}
  char c[sizeof(go<T>())];
}};\n"
        );
        program(name, &dep, &format!("extern int var;\n{main}"))
    };
    let (asks, reads) = ("int main() { return &var ? 7 : 50; }\n", "int main() { return var; }\n");
    let second = "int var = 7;\nint other = 50;\n";
    let defined = |p| Program { second: Some(second), ..p };
    let clang = [Some(50), Some(7)];
    // Nothing defines `var`: a weak one has no address.
    let weak = of("variable-weak", "__attribute__((weak)) int var", asks);
    known_wrong(&weak, SEVEN, clang);
    let label = of("variable-label", "int var asm(\"other\")", reads);
    known_wrong(&defined(label), SEVEN, clang);
    right(&[defined(of("variable-plain", "int var", reads))]);
}

/// A friend with a default argument has to be the only declaration of the
/// function ([dcl.fct.default]/4), so the image after the move is ill-formed.
/// The front end accepts it (Kiln WP-5769). This finding does not depend on
/// that: when the front end diagnoses the friend, the image is refused for
/// its `diagnostic` first, and the stop reasons here change.
#[test]
fn a_default_argument_that_the_move_adds_is_not_published() {
    let template = "template <class U> int probe(U, int);
template <class T> struct K { template <class U> friend int probe(U, int = 1) { return 1; } };\n";
    wrong(&program("added-default-template", template, MAIN), "probe", [None, None]);
    // Clang 19 accepts this one.
    let function = "int probe(int, int);
template <class T> struct K { friend int probe(T, int = 1) { return 1; } };\n";
    wrong(&program("added-default", function, MAIN), "probe(int, int)", [Some(7), None]);
}

#[test]
fn right_programs_whose_friend_adds_nothing_are_published() {
    let plain = CONSTRUCTOR.replace("friend __attribute__((constructor))", "friend");
    let again =
        CONSTRUCTOR.replace("\nint probe();", "\n__attribute__((constructor)) int probe();");
    let pure = PURE.replace("\nint probe", "\n__attribute__((const)) int probe");
    let inline = format!("inline {CALL}");
    // `K<char>` adds the attribute in both images.
    let started = "__attribute__((constructor)) int probe();";
    let mut both = friend("adds-twice", "int probe();", started, CALL);
    both.dep.push_str("constexpr int z = sizeof(K<char>);\n");
    right(&[
        // The calls that `const` drops are dropped before the move too.
        program("adds-const-again", &pure, &COUNTED.replace("n == 9", "n == 7")),
        program("adds-nothing", &plain, STARTED),
        program("adds-again", &again, &STARTED.replace("return n;", "return n - 43;")),
        friend("again-inline", "inline int probe();", "inline int probe();", &inline),
        // Kiln copies the default of the first declaration to the friend.
        friend(
            "again-default",
            "int probe(int = 1);",
            "int probe(int);",
            "int probe(int a) { return a; }\nint main() { return probe() + 6; }\n",
        ),
        // The two declarations name their parameters.
        friend(
            "again-parameter",
            "int probe(int *a __attribute__((nonnull)), int);",
            "int probe(int *b __attribute__((nonnull)), int);",
            "int probe(int *p, int) { return *p; }\nint main() { int v = 7; return probe(&v, 1); }\n",
        ),
        program(
            "plain-template",
            "template <class U> int probe(U u) { return u; }
template <class T> struct K { template <class U> friend int probe(U); };\n",
            "int main() { return probe(7); }\n",
        ),
        both,
    ]);
}

/// A known loss, before WP-696 too: the order unit does not hold a default
/// argument of an instantiated block-scope declaration
/// (`digest/instantiation-unheld`). The unit of `probe` has no difference: the
/// default argument is the declaration's own ([dcl.fct.default]/4).
#[test]
fn a_default_argument_at_block_scope_is_refused_for_the_order() {
    let dep = "int probe(int);
template <class T> struct K {
  template <class U> static auto go() { extern int probe(int = 1); return 1; }
  char c[sizeof(go<T>())];
};\n";
    let main = "int probe(int v) { return v; }\nint main() { return probe(7); }\n";
    let p = program("block-default", dep, main);
    refused(&p, "<order>", [SEVEN; 2], [Some(LADDERS.2), None]);
}

/// A block-scope using-declaration names the function (WP-602). What the
/// friend adds is found in the unit of `probe`.
#[test]
fn a_function_that_a_using_declaration_names_is_read() {
    let main = "int probe() { n = 50; return 1; }
int read() { using ::probe; return sizeof(probe()) == sizeof(int) ? n : 0; }
int main() { return read(); }\n";
    wrong(&program("using-adds", CONSTRUCTOR, main), "probe()", [Some(7), Some(50)]);
    let plain = CONSTRUCTOR.replace("friend __attribute__((constructor))", "friend");
    right(&[program("using-plain", &plain, main)]);
}

/// A known loss, before WP-696 too: the unit of a member of an instantiated
/// class reads every declaration of its chain, and the friend that completing
/// `K<int>` makes is one more. The ordinary mode publishes the right image.
#[test]
fn a_friend_that_is_a_member_of_an_instantiation_is_refused() {
    for (name, attribute) in [("member-plain", ""), ("member-cold", "__attribute__((cold))")] {
        let dep = format!(
            "template <class T> struct S {{ int f(); }};
template <class T> int S<T>::f() {{ return 7; }}
template <class T> struct K {{ friend {attribute} int S<T>::f(); }};\n"
        );
        let p = program(name, &dep, "int main() { return S<int>().f(); }\n");
        refused(&p, "S<int>::f()", [SEVEN; 2], [Some(LADDERS.2), None]);
    }
}

/// Two readers select different overloads by one macro text, so it is one
/// proposal and each reader's selection is the right one (WP-610). In the
/// second reader the text tries a candidate that completes `K<int>`. What the
/// friend does to `probe` there is a finding on another unit than the call,
/// and it refuses the text for both readers. A friend that adds nothing does
/// not.
#[test]
fn equal_texts_do_not_admit_what_an_instantiation_changes() {
    let header = "#pragma once
namespace legacy { namespace detail {
inline int take(int) { return 3; }
inline int take(long) { return 4; }
} }
#define TAKE(E) legacy::detail::take(E)\n";
    let main = "#include \"t.h\"\nint other();\nint main() { return TAKE(1) + other(); }\n";
    let candidate = "namespace acme { namespace detail { int take(const K<int> &); } }\n";
    let constructor = "__attribute__((constructor)) int probe();";
    let weak = "extern \"C\" __attribute__((weak)) int probe();";
    let started = "int probe() { n = 50; return 1; }\nint other() { return TAKE(1L) + n - 7; }\n";
    let asks = "int other() { int (*volatile p)() = probe; return TAKE(1L) + (p ? 43 : 0); }\n";
    for (name, first, friend, unit, after) in [
        ("adds", "int probe();", constructor, started, Some(50)),
        ("defines", weak, "int probe() { return 1; }", asks, Some(50)),
        ("nothing", "int probe();", "int probe();", started, None),
    ] {
        let dep = format!(
            "#pragma once\ninline int n = 7;\n{first}\n\
             template <class T> struct K {{ K(T); friend {friend} }};\n{candidate}"
        );
        let unit = format!("#include \"dep/d.h\"\n#include \"t.h\"\n{unit}");
        let extra = [("dep/d.h", &*dep), ("t.h", header), ("b.cpp", &unit)];
        for standard in STANDARDS {
            for (mode, options) in [(ENGINE.0, ENGINE.1), (LADDERS.0, LADDERS.1)] {
                let at = format!("one-text-{name}-{mode}-{standard}");
                let run = migrate_at(standard, &at, main, &extra, "", options, None);
                assert_eq!(run.code, 7, "{at}");
                let rewritten = run.patch.contains("+#define TAKE(E) ::acme::detail::take(E)");
                assert_eq!(rewritten, after.is_none(), "{at}: {}\n{:?}", run.patch, run.summary);
                if mode == ENGINE.0 {
                    let stop = if after.is_none() { "refusal_free" } else { "rejected" };
                    assert_eq!(run.stop(), stop, "{at}: {:?}", run.summary);
                }
                // What the refused text gives.
                let Some(after) = after else { continue };
                let moved = run.root.join("moved");
                fs::create_dir_all(moved.join("dep")).unwrap();
                let file = |name: &str, text: &str| {
                    fs::write(moved.join(name), text.replace("legacy", "acme")).unwrap();
                };
                file("m.cpp", main);
                for (name, text) in extra {
                    file(name, text);
                }
                let Some(gcc) = gcc("one text for two readers") else { continue };
                let mut build = with_linker(&gcc);
                build.arg(format!("-std={standard}")).args(["-w", "-I"]).arg(&moved);
                let units = ["m.cpp", "b.cpp"].map(|unit| moved.join(unit));
                let out = build.args(units).arg("-o").arg(moved.join("prog")).output().unwrap();
                assert!(out.status.success(), "{at}: {}", String::from_utf8_lossy(&out.stderr));
                let code = proc::program(moved.join("prog")).status().unwrap().code();
                assert_eq!(code, Some(after), "{at}");
            }
        }
    }
}
