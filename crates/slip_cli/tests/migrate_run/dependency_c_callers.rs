//! A dependency declares a function and a variable of C language linkage in the
//! old namespace, and an owned file defines them. The definitions stay with
//! the declarations (WP-622). Here owned code uses them, one form in each
//! program: the user moves, and what it writes names the entity that stays.
use super::dependency_friends::{MODES, OTHER_IMAGE, assert_writes, changed, migrate};

const DEP: &str = "namespace third {
inline int call(int (*f)(int)) { return f(7); }
template <int (*F)(int)> struct Function { static int go() { return F(7); } };
template <int *P> struct Variable { static int go() { return *P; } };
}
namespace legacy { extern \"C\" { int cf(int); extern int cv; } }
";
const DEFINITIONS: &str =
    "namespace legacy { extern \"C\" { int cf(int x) { return x; } int cv = 7; } }";

/// The modes in which the user is left where it is. The ordinary run leaves
/// each that finds a function by an unqualified name (`S6:ordinary_lookup`).
#[derive(Clone, Copy, PartialEq)]
enum Left {
    Never,
    Ordinary,
    /// The user declares the entity again, which says its namespace.
    Always,
}
use Left::{Always, Never, Ordinary};

/// The body of the user. `@` is where the image has `::legacy::`.
const FORMS: [(&str, &str, Left); 24] = [
    ("call", "return @cf(7);", Ordinary),
    ("qualified", "return legacy::cf(7);", Never),
    ("rooted", "return ::legacy::cf(7);", Never),
    ("address", "int (*p)(int) = &@cf; return p(7);", Ordinary),
    ("address-qualified", "int (*p)(int) = &legacy::cf; return p(7);", Never),
    ("decay", "auto p = @cf; return p(7);", Ordinary),
    ("noexcept", "return noexcept(@cf(7)) ? 9 : @cf(7);", Ordinary),
    ("decltype", "decltype(@cf(7)) x = 7; return x;", Ordinary),
    ("using-declaration", "using legacy::cf; return cf(7);", Never),
    ("using-directive", "using namespace legacy; return @cf(7);", Ordinary),
    ("lambda", "return [] { return @cf(7); }();", Ordinary),
    ("argument", "return third::call(@cf);", Ordinary),
    ("template-argument", "return third::Function<&@cf>::go();", Ordinary),
    ("template-argument-qualified", "return third::Function<legacy::cf>::go();", Never),
    ("redeclared", "extern int cf(int); return cf(7);", Always),
    ("variable", "return @cv;", Never),
    ("variable-qualified", "return legacy::cv;", Never),
    ("variable-address", "return *&@cv;", Never),
    ("variable-reference", "int &r = @cv; return r;", Never),
    ("variable-lambda", "return [] { return @cv; }();", Never),
    ("variable-using", "using legacy::cv; return cv;", Never),
    ("variable-template-argument", "return third::Variable<&@cv>::go();", Never),
    ("variable-written", "@cv = 7; return @cv;", Never),
    ("variable-redeclared", "extern int cv; return cv;", Always),
];

fn program(user: &str) -> String {
    format!(
        "#include \"dep/dep.h\"\n{DEFINITIONS}\n{user}\nint main() {{ return legacy::use(); }}\n"
    )
}

/// Run by hand as C++17 and C++20 too, and with the user as a member function
/// and as a function template: the same ends.
#[test]
fn the_user_of_a_c_function_or_variable_moves_and_the_definition_stays() {
    for (tag, body, left) in FORMS {
        let user =
            format!("namespace legacy {{ inline int use() {{ {} }} }}", body.replace('@', ""));
        for (options, mode) in MODES.into_iter().zip(["judged", "ladders", "ordinary"]) {
            let tag = &format!("c-user-{tag}");
            let run = migrate("c++23", tag, DEP, &program(&user), &[], options);
            assert_writes(&run, tag, &[OTHER_IMAGE]);
            let moved = format!(
                "+namespace acme {{ inline int use() {{ {} }} }}",
                body.replace('@', "::legacy::")
            );
            if left == Always || left == Ordinary && mode == "ordinary" {
                assert_eq!(changed(&run).len(), 1, "{tag} {mode}: {}", run.patch);
            } else {
                assert!(run.patch.lines().any(|l| l == moved), "{tag} {mode}: {}", run.patch);
            }
            assert!(!run.patch.contains(&format!("-{DEFINITIONS}")), "{tag} {mode}: {}", run.patch);
        }
    }
}

/// Known limit, a move that is lost: the call depends on the parameter of a
/// generic lambda, and the function it finds stays. Its user cannot take a
/// path there. The site ladders and the ordinary run leave the user, the
/// judged control publishes nothing. Before the definition stayed, the
/// function and its user moved in all three modes, and GCC built that image to
/// 7 as well: here nothing but the call uses the function.
#[test]
fn known_limit_the_user_of_a_c_function_in_a_generic_lambda_is_not_moved() {
    let user = "namespace legacy { struct A { }; }
namespace legacy { inline int use() { return [](auto x) { return cf(x); }(7); } }";
    for standard in ["c++20", "c++23"] {
        for (options, mode) in MODES.into_iter().zip(["judged", "ladders", "ordinary"]) {
            let run = migrate(standard, "c-generic", DEP, &program(user), &[], options);
            if mode == "judged" {
                assert_eq!((run.stop(), &*run.patch), ("rejected", ""), "{standard}");
                continue;
            }
            assert_writes(&run, mode, &[OTHER_IMAGE, "namespace acme { struct A { }; }"]);
            assert!(!run.patch.contains("+namespace acme { inline int use()"), "{}", run.patch);
        }
    }
}
