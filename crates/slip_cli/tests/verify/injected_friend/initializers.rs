//! The initializer of an instantiated variable asks for the class, and the
//! variable is first named where g++ and clang differ on whether it is
//! instantiated at once.

use super::{ALL, BACK, Program, SAME, program, refused};

const HEAD: &str = "struct Tag { friend constexpr int flag(Tag); };\n\
    template <int I> struct Inj { int v = I; friend constexpr int flag(Tag) { return 1; } };\n\
    template <int> struct K { };\n\
    template <class X, class = K<1>> struct Def { static constexpr int v = 0; };\n\
    template <class X> struct Def<X, K<flag(X{})>> { static constexpr int v = 1; };\n";

/// (name, more of the dependency, the initializer).
const INITIALIZERS: [(&str, &str, &str); 5] = [
    ("direct", "", "Inj<I>{}.v"),
    ("call", "template <int I> constexpr int mk() { return Inj<I>{}.v; }\n", "mk<I>()"),
    ("size", "", "int(sizeof(Inj<I>))"),
    (
        "member-class",
        "template <int I> struct Out {\n\
         struct In { int v = I; friend constexpr int flag(Tag) { return 1; } };\n};\n",
        "typename Out<I>::In{}.v",
    ),
    ("base", "template <int I> struct Der : Inj<I> { };\n", "int(sizeof(Der<I>))"),
];

/// (name, the variable, how it is named). `T` is its type, `V` its value.
const VARIABLES: [(&str, &str, &str); 3] = [
    ("template", "template <int I> inline T vt = V;\n", "vt<1>"),
    ("inline", "template <int I> struct N { static inline T m = V; };\n", "N<1>::m"),
    (
        "out-of-class",
        "template <int I> struct N { static T m; };\ntemplate <int I> T N<I>::m = V;\n",
        "N<1>::m",
    ),
];

/// Where the variable `X` is named.
const PLACES: [(&str, &str); 11] = [
    ("argument", "int w(int x = X);\n"),
    ("initializer", "struct S { int h = X; };\n"),
    ("member-argument", "struct S { int w(int x = X); };\n"),
    ("template-argument", "template <class U> int w(U, int x = X);\n"),
    ("template-initializer", "template <class U> struct S { int h = X; };\n"),
    ("template-member-argument", "template <class U> struct S { int w(int x = X); };\n"),
    ("lambda", "inline void w() { auto l = [](int x = X) { }; (void)l; }\n"),
    ("generic-lambda", "inline void w() { auto l = [](auto, int x = X) { }; (void)l; }\n"),
    ("local", "inline void w() { struct S { int h = X; }; }\n"),
    ("nested", "struct S { struct R { int h = X; }; int k(int x = X); };\n"),
    ("argument-lambda", "int w(int x = [](int y = X) { return 1; }());\n"),
];

/// The places inside a template that nothing uses.
const WAITING: [&str; 4] =
    ["template-argument", "template-initializer", "template-member-argument", "generic-lambda"];

const READ: &str = "int k = Def<Tag>::v;\n";
const MAIN: &str = "int main() { return 7 + 43 * k; }\n";

fn dependency(ty: &str, variable: &str, (_, more, value): (&str, &str, &str)) -> String {
    format!("{HEAD}{more}{}", variable.replace('T', ty).replace('V', value))
}

/// The two images: `a` then `b`, and `b` then `a`.
fn exchanged(
    name: &str,
    dep: &str,
    (a, b, end): (&str, &str, &str),
    clang: (u8, u8),
    gcc: (u8, u8),
) -> Program {
    let pre = format!("namespace legacy {{ struct E {{ int v; }}; }}\n{a}{b}{end}");
    let post = format!("namespace acme {{ struct E {{ int v; }}; }}\n{b}{a}{end}");
    program(name, dep, (&pre, Some(&post)), ALL, clang, gcc)
}

pub(super) fn programs() -> Vec<Program> {
    let mut all = Vec::new();
    for (kind, ty) in [("plain", "int"), ("const", "const int")] {
        let mut add = |name: &str, (variable, named): (&str, &str), place: &str, init, gcc| {
            let dep = dependency(ty, variable, init);
            let place = place.replace('X', named);
            all.push(exchanged(&format!("{kind}-{name}"), &dep, (&place, READ, MAIN), SAME, gcc));
        };
        for (variable, declared, named) in VARIABLES {
            for (place, text) in PLACES {
                let name = format!("{variable}-{place}");
                // g++ waits for the template's use if the variable is no
                // constant, and then neither compiler sees a difference.
                let waits = kind == "plain" && WAITING.contains(&place);
                let gcc = if waits { SAME } else { BACK };
                add(&name, (declared, named), text, INITIALIZERS[0], gcc);
            }
        }
        let (_, declared, named) = VARIABLES[0];
        for init in &INITIALIZERS[1..] {
            add(&format!("by-{}", init.0), (declared, named), PLACES[0].1, *init, BACK);
        }
    }
    // Read by a constant initialization, once and for all.
    let late = "extern int late; inline int look() { return late; }\nint early = look();\n\
                int late = flag(Tag{});\n";
    let end = "int z = sizeof(Inj<1>);\nint main() { return early == 0 ? 7 : 50; }\n";
    for (name, ty, clang) in [("late-plain", "int", SAME), ("late-const", "const int", BACK)] {
        let dep = dependency(ty, VARIABLES[0].1, INITIALIZERS[0]);
        all.push(exchanged(name, &dep, ("int w(int x = vt<1>);\n", late, end), clang, BACK));
    }
    // Right: the variable is named after the read in both images.
    let dep = dependency("int", VARIABLES[0].1, INITIALIZERS[0]);
    let (named, other) = ("int w(int x = vt<1>);\n", "inline int f0() { return 0; }\n");
    let pre = format!("namespace legacy {{ struct E {{ int v; }}; }}\n{READ}{named}{other}{MAIN}");
    let post = format!("namespace acme {{ struct E {{ int v; }}; }}\n{READ}{other}{named}{MAIN}");
    all.push(program("named-after", &dep, (&pre, Some(&post)), ALL, SAME, SAME));
    all
}

#[test]
fn a_variable_whose_initializer_asks_for_the_class() {
    let all = programs();
    let right = all.iter().filter(|p| p.right()).count();
    assert_eq!((all.len(), right), (77, 13));
    refused("friend-initializers", &all);
}
