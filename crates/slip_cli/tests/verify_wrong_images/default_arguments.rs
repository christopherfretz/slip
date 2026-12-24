//! One function can have several default arguments for a parameter: a
//! declaration in a block has its own, and so has one with C language linkage
//! in another namespace ([dcl.fct.default]/4). An image in which a call takes
//! the default of another declaration calls the same function with another
//! value (`spec/digest-kinds.md` §7 "Shared nodes", WP-727).

use super::block_scope_names::{In, MOVES, STANDARDS};

/// A program whose moved namespace `llvm::@` holds what a default can name,
/// and `functions`.
fn program(functions: &str, rest: &str) -> String {
    format!(
        "namespace llvm {{ namespace @ {{ inline constexpr int k = 5; enum class E {{ x = 6 }};\n\
         {functions}\n}} }}\n{rest}\n"
    )
}

/// `main` returns `llvm::@::g()`.
fn through_g(functions: &str) -> String {
    program(functions, "int main() { return llvm::@::g(); }")
}

/// A function with the default 1 at namespace scope.
const PICK: &str = "inline int pick(int, int b = 1) { return b; }";

struct Case {
    name: &'static str,
    /// The program: `@` is the moved namespace, `#` the changed text.
    text: String,
    /// The changed text in the subject and in the right image, and in the
    /// wrong image.
    written: [&'static str; 2],
    /// Clang's value of the subject and of the wrong image.
    values: [i32; 2],
    /// The finding of the wrong image.
    finding: (&'static str, &'static str),
}

const MAIN: (&str, &str) = ("changed", "main()");
const G: (&str, &str) = ("changed", "llvm::sys::g()");
const ROOTED: [&str; 2] = ["pick(0)", "::llvm::@::pick(0)"];

/// Every case's right image is the subject moved, so its default names an
/// entity whose name changes.
#[allow(clippy::too_many_lines, reason = "one case per kind of declaration")]
fn cases() -> Vec<Case> {
    let case = |name, text, written, values, finding| Case { name, text, written, values, finding };
    let two_namespaces = |main: &str| {
        program(
            "extern \"C\" int pick(int, int = k);",
            &format!(
                "namespace other {{ extern \"C\" int pick(int, int = 9); }}\n\
                 extern \"C\" int pick(int, int b) {{ return b; }}\nint main() {{ {main} }}"
            ),
        )
    };
    vec![
        case(
            "block",
            through_g(&format!("{PICK} inline int g() {{ int pick(int, int = k); return #; }}")),
            ROOTED,
            [5, 1],
            G,
        ),
        case(
            "into-the-block",
            through_g(&format!("{PICK} inline int g() {{ int pick(int, int = k); return #; }}")),
            ["::llvm::@::pick(0)", "pick(0)"],
            [1, 5],
            G,
        ),
        case(
            "added-in-a-reopened-namespace",
            program(
                "int pick(int, int);",
                "namespace llvm { namespace @ { int pick(int, int = int(E::x)); } }\n\
                 namespace llvm { namespace @ { int pick(int, int b) { return b; }\n\
                 int g() { int pick(int, int = k); return #; } } }\n\
                 int main() { return llvm::@::g(); }",
            ),
            ROOTED,
            [5, 6],
            G,
        ),
        case(
            "c-linkage",
            two_namespaces("return #(0);"),
            ["llvm::@::pick", "other::pick"],
            [5, 9],
            MAIN,
        ),
        case(
            "c-linkage-and-a-block",
            two_namespaces("int pick(int, int = 8); return #(0);"),
            ["llvm::@::pick", "pick"],
            [5, 8],
            MAIN,
        ),
        case(
            "using-declaration",
            two_namespaces("using #::pick; return pick(0);"),
            ["llvm::@", "other"],
            [5, 9],
            MAIN,
        ),
        case(
            "friend-definition",
            through_g(
                "struct S { friend int pick(S, int b) { return b; } }; int pick(S, int = k);\n\
                 inline int g() { int pick(S, int = 9); return #(S{}); }",
            ),
            ["pick", "::llvm::@::pick"],
            [9, 5],
            G,
        ),
        case(
            "lambda",
            through_g(&format!(
                "{PICK} inline int g() {{ int pick(int, int = k); return [] {{ return #; }}(); }}"
            )),
            ROOTED,
            [5, 1],
            G,
        ),
        case(
            "member-of-a-local-class",
            through_g(&format!(
                "{PICK} inline int g() {{ int pick(int, int = k);\n\
                 struct L {{ int m() {{ return #; }} }}; return L().m(); }}"
            )),
            ROOTED,
            [5, 1],
            G,
        ),
        case(
            "default-of-a-default",
            through_g(&format!(
                "{PICK} int over(int b) {{ return b; }}\n\
                 inline int g() {{ int pick(int, int = k); int over(int = #); return over(); }}"
            )),
            ROOTED,
            [5, 1],
            G,
        ),
        case(
            "names-a-parameter",
            through_g(&format!(
                "{PICK} inline int g() {{ int pick(int p, int = sizeof(p) + k); return #; }}"
            )),
            ROOTED,
            [9, 1],
            G,
        ),
        case(
            "in-an-instantiation",
            two_namespaces("return t<int>();")
                .replace("int main", "template <class T> int t() { return #(T(0)); }\nint main"),
            ["llvm::@::pick", "other::pick"],
            [5, 9],
            ("derived_changed", "t<int>()::<definition>"),
        ),
        case(
            "in-a-constructor",
            two_namespaces("return A().v;")
                .replace("int main", "struct A { int v; A(int a = #(0)) : v(a) {} };\nint main"),
            ["llvm::@::pick", "other::pick"],
            [5, 9],
            ("changed", "A::A(int)"),
        ),
    ]
}

/// The subject, the wrong image and the right one.
fn images(case: &Case) -> [String; 3] {
    let [before, wrong] = case.written;
    let at = |text: &str, name: &str| case.text.replace('#', text).replace('@', name);
    [at(before, "sys"), at(wrong, "msys"), at(before, "msys")]
}

#[test]
fn a_call_that_takes_the_default_of_another_declaration_is_rejected() {
    for case in cases() {
        let [pre, wrong, right] = images(&case);
        let Case { name, values: [before, after], finding, .. } = case;
        for standard in STANDARDS {
            let of = In { standard, dep: "" };
            let values = [&pre, &wrong, &right].map(|t| of.value("default-argument", t));
            assert_eq!(values, [before, after, before], "{name} {standard}");
            of.rejected(&format!("default-{name}"), MOVES, &pre, &wrong, &[finding]);
            of.accepted(&format!("default-{name}-right"), MOVES, &pre, &right);
        }
    }
}

/// Two declarations with the same default: which one a call takes changes
/// nothing, and the image is accepted.
#[test]
fn a_call_that_takes_the_same_default_from_another_declaration_is_accepted() {
    let text = through_g(
        "inline int pick(int, int b = k) { return b; }\n\
         inline int g() { int pick(int, int = k); return #; }",
    );
    for standard in STANDARDS {
        let of = In { standard, dep: "" };
        let [pre, post] = [("pick(0)", "sys"), ("::llvm::@::pick(0)", "msys")]
            .map(|(call, name)| text.replace('#', call).replace('@', name));
        assert_eq!([&pre, &post].map(|t| of.value("same-default", t)), [5, 5]);
        of.accepted("same-default", MOVES, &pre, &post);
    }
}

/// Another number of defaults: a second default that only
/// one image has is a difference of every call that takes one, although this
/// call takes the same default in both.
#[test]
fn another_number_of_defaults_in_the_image_is_a_difference() {
    let text = program(
        "extern \"C\" int pick(int, int = k);",
        "namespace other { extern \"C\" int pick(int, int #); }\n\
         extern \"C\" int pick(int, int b) { return b; }\n\
         int main() { return llvm::@::pick(0); }",
    );
    for standard in STANDARDS {
        let of = In { standard, dep: "" };
        let one = |more: &str, name: &str| text.replace('#', more).replace('@', name);
        let (two, single) = (one("= 9", "sys"), one("", "sys"));
        let images = [one("", "msys"), one("= 9", "msys")];
        assert_eq!([&two, &single, &images[0], &images[1]].map(|t| of.value("count", t)), [5; 4]);
        of.rejected("fewer-defaults", MOVES, &two, &images[0], &[MAIN]);
        of.rejected("more-defaults", MOVES, &single, &images[1], &[MAIN]);
        of.accepted("as-many-defaults", MOVES, &two, &images[1]);
        of.accepted("as-many-defaults-one", MOVES, &single, &images[0]);
    }
}

/// Where only one declaration can give a parameter a default, the function's
/// own unit tells: a member defined outside its class, a template and its
/// specialization, a constructor, a friend, and members found through a
/// using-declaration of a class.
#[test]
fn the_only_default_of_a_function_is_compared_in_the_function() {
    for (name, functions, main, written, values) in [
        (
            "member-outside",
            "struct S { int m(int, int); }; inline int S::m(int, int b = #) { return b; }",
            "llvm::@::S().m(0)",
            ["k", "9"],
            [5, 9],
        ),
        (
            "constructor",
            "struct S { int v; S(int, int); }; inline S::S(int, int b = #) : v(b) {}",
            "llvm::@::S(0).v",
            ["k", "9"],
            [5, 9],
        ),
        (
            "template",
            "template <class T> int f(T, int b = #) { return b; }",
            "llvm::@::f(0)",
            ["k", "9"],
            [5, 9],
        ),
        (
            "specialization",
            "template <class T> int f(T, int b = #) { return b; }\n\
             template <> inline int f<int>(int, int b) { return b + 1; }",
            "llvm::@::f(0)",
            ["k", "9"],
            [6, 10],
        ),
        (
            "friend",
            "struct S { friend int f(S, int b = #) { return b; } };",
            "f(llvm::@::S())",
            ["k", "9"],
            [5, 9],
        ),
        (
            "using-in-a-class",
            "struct A { int f(int, int b = k) { return b; } };\n\
             struct B { int f(int, int b = 9) { return b; } };\n\
             struct S : A, B { using #::f; };",
            "llvm::@::S().f(0)",
            ["A", "B"],
            [5, 9],
        ),
    ] {
        let text = program(functions, &format!("int main() {{ return {main}; }}"));
        for standard in STANDARDS {
            let of = In { standard, dep: "" };
            let [before, wrong] = written;
            let [pre, wrong, right] = [(before, "sys"), (wrong, "msys"), (before, "msys")]
                .map(|(text_, at)| text.replace('#', text_).replace('@', at));
            let seen = [&pre, &wrong, &right].map(|t| of.value("only-default", t));
            assert_eq!(seen, [values[0], values[1], values[0]], "{name} {standard}");
            let (result, _) = of.image(&format!("only-{name}"), MOVES, &pre, &wrong);
            assert_eq!(result.states, ["mismatch"], "{name} {standard}: {result:?}");
            of.accepted(&format!("only-{name}-right"), MOVES, &pre, &right);
        }
    }
}

/// Two sibling blocks declare the function. The front end gives the second
/// declaration the default of the first, so it records that the second call
/// takes it, where the program calls the other function.
const SIBLINGS: &str = "inline int pick(int, int b = 12) { return b; }\n\
     inline int pick(long) { return 50; }\n\
     inline int g() { { int pick(int, int = 12); pick(0); }\n\
     { int pick(int, int); int pick(long); return #; } }";

/// A known wrong acceptance: the second call becomes one of the first
/// function, 50 becomes 12. The records of the two images agree
/// (Kiln WP-5894).
#[test]
fn known_wrong_a_default_of_a_sibling_block_hides_another_call() {
    let text = through_g(SIBLINGS);
    for standard in STANDARDS {
        let of = In { standard, dep: "" };
        let [pre, post] = [("pick(0)", "sys"), ("::llvm::@::pick(0)", "msys")]
            .map(|(call, name)| text.replace('#', call).replace('@', name));
        assert_eq!([&pre, &post].map(|t| of.value("sibling-default", t)), [50, 12]);
        of.accepted("sibling-default", MOVES, &pre, &post);
    }
}

/// Two sibling blocks that each give the function a default. The program is
/// valid, and the front end reports the second default as a redefinition
/// (Kiln WP-5894). An image with it is rejected, never accepted wrong.
#[test]
fn an_image_with_a_default_in_each_of_two_blocks_is_a_rejected_candidate() {
    let text = through_g(
        "inline int pick(int, int b) { return b; }\n\
         inline int g() { { int pick(int, int = 12); pick(0); }\n\
         { int pick(int, int #); return pick(0 $); } }",
    );
    for standard in STANDARDS {
        let of = In { standard, dep: "" };
        let [pre, post] =
            [("", ", 13", "sys"), ("= 13", "", "msys")].map(|(default, given, at)| {
                text.replace('#', default).replace('$', given).replace('@', at)
            });
        assert_eq!([&pre, &post].map(|t| of.value("two-defaults", t)), [13, 13]);
        let (result, _) = of.judged("two-defaults", MOVES, &pre, &post);
        assert!(!result.accepted(), "{standard}: {result:?}");
        assert_eq!(result.states, ["not_parsed"], "{standard}");
    }
}

/// A known limit: the second of two defaults holds a lambda-expression, and a
/// call takes it. The closure type is local to the function, whose own unit
/// writes the first default, so the call has no name for it. The image is
/// right and is refused as `indeterminate`. In the first default a lambda has
/// a name.
#[test]
fn limit_a_lambda_in_one_of_several_defaults_is_indeterminate() {
    let text = program(
        "",
        "namespace one { extern \"C\" int pick(int, int = 9); }\n\
         namespace two { extern \"C\" int pick(int, int = [] { return llvm::@::k; }()); }\n\
         extern \"C\" int pick(int, int b) { return b; }\n\
         int main() { return #::pick(0); }",
    );
    for standard in STANDARDS {
        let of = In { standard, dep: "" };
        let [pre, post, wrong] = [("two", "sys"), ("two", "msys"), ("one", "msys")]
            .map(|(scope, name)| text.replace('#', scope).replace('@', name));
        assert_eq!([&pre, &post, &wrong].map(|t| of.value("lambda", t)), [5, 5, 9]);
        let first = |text: &str| text.replace("two::pick(0)", "one::pick(0)");
        of.accepted("lambda-not-taken", MOVES, &first(&pre), &wrong);
        for (name, image) in [("lambda-right", &post), ("lambda-wrong", &wrong)] {
            let finding = ("indeterminate", "main()");
            let (result, _) = of.image(name, MOVES, &pre, image);
            assert_eq!(result.states, ["indeterminate_only", "mismatch"], "{name}: {result:?}");
            assert!(result.findings.iter().any(|(k, n)| (&**k, &**n) == finding), "{result:?}");
        }
    }
}
