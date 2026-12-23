//! Variables whose definitions the program only instantiates (WP-631): when
//! they are initialised, against the ordinary variables and against each
//! other, follows what the unit instantiates and where, so an image in which
//! overload resolution drops another candidate, or a declaration moved, can
//! print another value with no other difference (`spec/verify.md` §4 step 1b,
//! the effects unit).
//!
//! Each program has the exit statuses of both images with clang and with
//! g++, the same at C++17, C++20 and C++23. One of the two compilers is
//! enough to make an image wrong. [`the_exits_are_those_of_the_table`]
//! compiles them all.
//!
//! The tests that wait for the front end's record of instantiated variable
//! definitions, or for the finding on a friend that an instantiated class
//! defines, are ignored and say which: without them the wrong images are
//! accepted.

use slip_model::json::Value;

use super::{Fixture, get, image, str_at, u64_at};

#[path = "instantiated_variables/late_bodies.rs"]
mod late_bodies;
#[path = "instantiated_variables/need_order.rs"]
mod need_order;

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];

struct Program {
    name: String,
    /// The header of the dependency, not moved.
    dep: String,
    pre: String,
    post: String,
    /// A second source file of the program, which no image changes and
    /// verify is not given; empty for none.
    other: &'static str,
    /// The exits of the two images.
    clang: (u8, u8),
    gcc: (u8, u8),
}

/// A program whose image is `pre` with `legacy` renamed, or `post`.
fn program(
    name: &str,
    dep: &str,
    pre: &str,
    post: Option<&str>,
    clang: (u8, u8),
    gcc: (u8, u8),
) -> Program {
    let post = post.map_or_else(|| pre.replace("legacy", "acme"), str::to_owned);
    let (name, dep, pre) = (name.to_owned(), dep.to_owned(), pre.to_owned());
    Program { name, dep, pre, post, other: "", clang, gcc }
}

/// `next()` counts the initialisations: a variable's value is its place.
const NEXT: &str = "inline int n = 0;\ninline int next() { return ++n; }\n";

/// `X<T>::m` is instantiated by the call `hit(legacy::E{})` if `acme` has a
/// `hit` that names it in its signature and is dropped.
const HIT: &str = "\
template <bool B, class T = int> struct eif {};\n\
template <class T> struct eif<true, T> { using type = T; };\n\
template <class T> struct I { using type = int; };\n\
struct A { template <class T> A(T) {} };\n\
inline int hit(A) { return 0; }\n";

const CONST_X: &str = "template <class T> struct X { static const int m; };\n\
                       template <class T> const int X<T>::m = next();\n";
const PLAIN_X: &str = "template <class T> struct X { static int m; };\n\
                       template <class T> int X<T>::m = next();\n";
/// Reads `X<T>::m` in a body and not in an expression.
const FF: &str =
    "template <class T> constexpr int ff(bool b) { if (b) return *&X<T>::m; return 1; }\n";

const E: &str = "namespace legacy { struct E { int v; }; }\n";
const E_MOVED: &str = "namespace acme { struct E { int v; }; }\n";
const NAMES_INT: &str = "(X<typename I<T>::type>::m, sizeof(T) > 99)";

/// The dependency with a candidate of `acme` whose signature has `condition`.
fn candidate(x: &str, condition: &str) -> String {
    format!(
        "{NEXT}{HIT}{x}namespace legacy {{}}\nnamespace acme {{\n\
         template <class T> typename eif<{condition}, int>::type hit(T) {{ return 1; }}\n}}\n"
    )
}

/// The candidate instantiates the variable earlier than the program does.
fn candidates() -> Vec<Program> {
    let int = candidate(CONST_X, NAMES_INT);
    let pointer = candidate(CONST_X, "(X<T*>::m, sizeof(T) > 99)");
    let address = candidate(PLAIN_X, "(&X<typename I<T>::type>::m == nullptr)");
    let chained = |x: &str| candidate(&format!("{x}{FF}"), "(ff<typename I<T>::type>(false) == 2)");
    let wrong = |name, dep: &str, rest: &str, clang, gcc| {
        program(name, dep, &format!("{E}{rest}"), None, clang, gcc)
    };
    let x = "int x = hit(legacy::E{});\n";
    let main = "int main() { return a * 16 + c * 4 + X<int>::m; }\n";
    let cross = format!("{x}int a = next();\nconst int* u = &X<int>::m;\nint c = next();\n{main}");
    let plain = cross.replace("const int*", "int*");
    let explicit = |what: &str| format!("{x}int a = next();\n{what}\nint c = next();\n{main}");
    vec![
        wrong("cross", &int, &cross, (45, 45), (30, 45)),
        wrong("cross-dep", &pointer, &cross.replace("<int>", "<legacy::E*>"), (45, 45), (30, 45)),
        wrong(
            "swap",
            &int,
            &format!(
                "{x}const int* u1 = &X<long>::m;\nconst int* u = &X<int>::m;\n\
                 int main() {{ return X<long>::m * 16 + X<int>::m; }}\n"
            ),
            (18, 33),
            (18, 33),
        ),
        wrong(
            "swap-dep",
            &pointer,
            &format!(
                "{x}const int* u1 = &X<long>::m;\nconst int* u = &X<legacy::E*>::m;\n\
                 int main() {{ return X<long>::m * 16 + X<legacy::E*>::m; }}\n"
            ),
            (18, 33),
            (18, 33),
        ),
        wrong(
            "static-assert",
            &int,
            "int a = next();\nstatic_assert(sizeof(int) == 4);\n\
             static_assert(sizeof(hit(legacy::E{})) == 4);\nint b = next();\n\
             const int* u = &X<int>::m;\nint c = next();\n\
             int main() { return a * 64 + b * 16 + c * 4 + X<int>::m; }\n",
            (193, 193),
            (115, 130),
        ),
        wrong(
            "members",
            &int,
            "struct Y {\nstatic inline int p = next() + hit(legacy::E{});\n\
             static inline int q = next();\nstatic inline int r = next() + 0 * X<int>::m;\n};\n\
             int main() { return Y::p * 64 + Y::q * 16 + Y::r * 4 + X<int>::m; }\n",
            (193, 193),
            (115, 193),
        ),
        wrong("not-const", &address, &plain, (45, 45), (30, 45)),
        wrong("chained", &chained(CONST_X), &cross, (45, 45), (30, 45)),
        wrong("chained-not-const", &chained(PLAIN_X), &plain, (45, 45), (30, 45)),
        wrong("explicit-class", &int, &explicit("template struct X<int>;"), (45, 45), (30, 45)),
        wrong(
            "explicit-member",
            &int,
            &explicit("template const int X<int>::m;"),
            (45, 45),
            (30, 45),
        ),
    ]
}

/// The first need moves with the declaration that has it.
fn moves() -> Vec<Program> {
    let dep = format!("{NEXT}{CONST_X}");
    let wrong = |name, pre: &str, post: &str, clang, gcc| {
        let (pre, post) = (format!("{E}{pre}"), format!("{E_MOVED}{post}"));
        program(name, &dep, &pre, Some(&post), clang, gcc)
    };
    let main = "int c = next();\nint main() { return a * 16 + c * 4 + X<int>::m; }\n";
    let across = |name, what: &str| {
        let (pre, post) =
            (format!("{what}int a = next();\n{main}"), format!("int a = next();\n{what}{main}"));
        wrong(name, &pre, &post, (45, 45), (45, 30))
    };
    let nested = |first: &str, second: &str| {
        format!(
            "struct O {{\nstatic inline int p = next();\n{first}{second}\
             static inline int r = next();\n}};\n\
             int main() {{ return O::p * 64 + O::R::q * 16 + O::r * 4 + X<int>::m; }}\n"
        )
    };
    let check = "static_assert(&X<int>::m != nullptr);\n";
    let inner = "struct R { static inline int q = next(); };\n";
    let class = "struct Q { int g(); };\n";
    let body = "int Q::g() { return X<int>::m; }\n";
    vec![
        across("body", "inline int w() { return X<int>::m; }\n"),
        across("move-explicit-class", "template struct X<int>;\n"),
        across("move-explicit-member", "template const int X<int>::m;\n"),
        wrong(
            "body-out-of-class",
            &format!("{class}{body}int a = next();\n{main}"),
            &format!("{class}int a = next();\n{body}{main}"),
            (45, 45),
            (45, 30),
        ),
        wrong("nested-class", &nested(check, inner), &nested(inner, check), (193, 193), (130, 115)),
        // Constant-initialised, but its destructor runs.
        program(
            "over-a-destructor",
            DESTRUCTORS,
            &format!("{E}{READS_D}D d{{2}};\nint main() {{ return 0; }}\n"),
            Some(&format!("{E_MOVED}D d{{2}};\n{READS_D}int main() {{ return 0; }}\n")),
            (9, 9),
            (9, 6),
        ),
    ]
}

/// The exit status is the order of the destructors.
const DESTRUCTORS: &str = "extern \"C\" void _exit(int);\ninline int n = 0;\n\
    struct D { int k; constexpr D(int k) : k(k) {} ~D() { n = n * 4 + k; } };\n\
    struct Last { ~Last() { _exit(n); } };\ninline Last last;\n\
    template <int I> struct N { static inline D m{I}; };\n";
const READS_D: &str = "inline int h() { return N<1>::m.k; }\n";

/// The first need moves within its gap, or the gap does not change what
/// runs.
fn right() -> Vec<Program> {
    let int = candidate(CONST_X, NAMES_INT);
    let dep = format!("{NEXT}{CONST_X}");
    let main = "int main() { return a * 16 + c * 4 + X<int>::m; }\n";
    let written = |name, pre: &str, post: &str, clang: u8, gcc: u8| {
        program(name, &dep, pre, Some(post), (clang, clang), (gcc, gcc))
    };
    let renamed = |name, rest: &str, clang: u8, gcc: u8| {
        program(name, &int, &format!("{E}{rest}"), None, (clang, clang), (gcc, gcc))
    };
    let nested = |first: &str, second: &str| {
        format!(
            "struct O {{\nstatic inline int p = next();\nstruct R {{\n{first}{second}}};\n\
             static inline int r = next();\n}};\n\
             int main() {{ return O::p * 64 + O::R::q * 16 + O::r * 4 + X<int>::m; }}\n"
        )
    };
    let (body, q) = ("int g() { return X<int>::m; }\n", "static inline int q = next();\n");
    let mut all = vec![
        renamed(
            "same-gap",
            &format!(
                "int a = next();\nint f1() {{ return hit(legacy::E{{}}); }}\n\
                 int f2() {{ return X<int>::m; }}\nint c = next();\n{main}"
            ),
            45,
            30,
        ),
        // A body is read after all members.
        written(
            "nested-body",
            &format!("{E}{}", nested(body, q)),
            &format!("{E_MOVED}{}", nested(q, body)),
            193,
            112,
        ),
        written(
            "split-block",
            "namespace legacy {\nstruct E { int v; };\nint a = next();\n\
             inline int f() { return X<int>::m; }\nint c = next();\n}\n\
             int main() { return legacy::a * 16 + legacy::c * 4 + X<int>::m; }\n",
            "namespace acme {\nstruct E { int v; };\nint a = next();\n}\n\
             namespace acme {\ninline int f() { return X<int>::m; }\n}\n\
             namespace acme {\nint c = next();\n}\n\
             int main() { return acme::a * 16 + acme::c * 4 + X<int>::m; }\n",
            45,
            30,
        ),
    ];
    // An unevaluated operand needs no definition.
    let (w, a) = ("int w(int x = sizeof(X<int>::m));\n", "int a = next();\n");
    let main = "int main() { return a * 16 + X<int>::m; }\n";
    let (pre, post) = (format!("{E}{w}{a}{main}"), format!("{E_MOVED}{a}{w}{main}"));
    all.push(written("unevaluated-argument", &pre, &post, 33, 18));
    // Over a variable that does nothing at start-up and at exit.
    let h = "inline int h() { return X<int>::m; }\n";
    let main = "int a = next();\nint main() { return a * 4 + X<int>::m; }\n";
    for (name, k) in [
        ("over-const", "const int k = 7;\n"),
        ("over-constexpr", "constexpr int k = 7;\n"),
        ("over-plain", "int k = 7;\n"),
    ] {
        let (pre, post) = (format!("{E}{h}{k}{main}"), format!("{E_MOVED}{k}{h}{main}"));
        all.push(written(name, &pre, &post, 9, 9));
    }
    all
}

/// An `extern template` names the variable or its class. g++ places the
/// definition neither at the first need nor always where the unit has it,
/// and the record does not say where.
fn extern_templates() -> Vec<Program> {
    let mut all = Vec::new();
    let x = "int x = hit(legacy::E{});\n";
    let need = "int* u = &X<int>::m;\n";
    let (a, c) = ("int a = next();\n", "int c = next();\n");
    let main = "int main() { return a * 16 + c * 4 + X<int>::m; }\n";
    let address = "(&X<typename I<T>::type>::m == nullptr)";
    let inline_x = "template <class T> struct X { static inline int m = next(); };\n";
    for (kind, dep, named, elsewhere) in [
        ("class", candidate(PLAIN_X, address), "struct X<int>;\n", OTHER_CLASS),
        ("member", candidate(PLAIN_X, address), "int X<int>::m;\n", OTHER_MEMBER),
        ("inline-class", candidate(inline_x, address), "struct X<int>;\n", OTHER_INLINE),
    ] {
        let (declared, defined) = (format!("extern template {named}"), format!("template {named}"));
        let mut add = |shape: &str, pre: String, post: Option<String>, gcc| {
            let (pre, post) = (format!("{E}{pre}"), post.map(|p| format!("{E_MOVED}{p}")));
            let name = format!("extern-{kind}-{shape}");
            all.push(program(&name, &dep, &pre, post.as_deref(), (45, 45), gcc));
        };
        // Wrong: the definition moves over `c`.
        add(
            "definition-moved",
            format!("{declared}{need}{a}{defined}{c}{main}"),
            Some(format!("{declared}{need}{a}{c}{defined}{main}")),
            (30, 27),
        );
        // Right, and refused with the wrong ones.
        add("first", format!("{declared}{x}{a}{defined}{need}{c}{main}"), None, (30, 30));
        add("middle", format!("{x}{a}{need}{declared}{defined}{c}{main}"), None, (27, 27));
        add("last", format!("{x}{a}{need}{declared}{c}{defined}{main}"), None, (27, 27));
        add(
            "need-moved",
            format!("{declared}{need}{a}{c}{defined}{main}"),
            Some(format!("{declared}{a}{need}{c}{defined}{main}")),
            (27, 27),
        );
        // Right: defined in another file, after `a` and `c`.
        for (shape, body) in [
            ("elsewhere-before", format!("{declared}{x}{a}{need}{c}{main}")),
            ("elsewhere-after", format!("{x}{a}{need}{c}{main}{declared}")),
        ] {
            let mut p = program(
                &format!("extern-{kind}-{shape}"),
                &dep,
                &format!("{E}{body}"),
                None,
                (27, 27),
                (27, 27),
            );
            p.other = elsewhere;
            all.push(p);
        }
    }
    all
}

/// The other file of a program: `n` and `next` as in [`NEXT`].
const OTHER_CLASS: &str = "inline int n = 0;\ninline int next() { return ++n; }\n\
    template <class T> struct X { static int m; };\n\
    template <class T> int X<T>::m = next();\ntemplate struct X<int>;\n";
const OTHER_MEMBER: &str = "inline int n = 0;\ninline int next() { return ++n; }\n\
    template <class T> struct X { static int m; };\n\
    template <class T> int X<T>::m = next();\ntemplate int X<int>::m;\n";
const OTHER_INLINE: &str = "inline int n = 0;\ninline int next() { return ++n; }\n\
    template <class T> struct X { static inline int m = next(); };\ntemplate struct X<int>;\n";

/// The first need is written in a default argument or default member
/// initialiser. g++ takes it for the need, clang the first use of the
/// argument or initialiser.
fn defaults() -> Vec<Program> {
    let dep = format!(
        "{NEXT}template <int I> struct N {{ static inline int m = next(); }};\n\
         template <int I> int vt = next();\n\
         template <int I> constexpr int* get() {{ return &N<I>::m; }}\n\
         template <int I> inline int* address = &N<I>::m;\n\
         template <int I> inline int* called = get<I>();\n\
         template <int I> inline int* const constant = &N<I>::m;\n\
         template <int I> inline int (*closure)() = +[] {{ return N<I>::m; }};\n"
    );
    let image = |name: &str, pre: &str, post: &str, clang, gcc| {
        let (pre, post) = (format!("{E}{pre}"), format!("{E_MOVED}{post}"));
        program(name, &dep, &pre, Some(&post), clang, gcc)
    };
    let argument = |t: &str, v: &str| format!("int w({t} x = {v});\n");
    let initializer = |t: &str, v: &str| format!("struct S {{ {t} x = {v}; }};\n");
    let mut all = Vec::new();
    let f = "inline int f() { return N<2>::m; }\n";
    let main = "int main() { return N<1>::m * 16 + N<2>::m; }\n";
    for (kind, v) in [("member", "N<1>::m"), ("template", "vt<1>")] {
        for (shape, d) in [("argument", argument("int", v)), ("initializer", initializer("int", v))]
        {
            // The naming crosses an ordinary variable.
            let a = "int a = next();\n";
            for (used, sum, clang, gcc) in [
                ("used", format!(" + {v}"), (33, 33), (33, 18)),
                ("unused", String::new(), (16, 16), (32, 16)),
            ] {
                let main = format!("int main() {{ return a * 16{sum}; }}\n");
                all.push(image(
                    &format!("{shape}-{kind}-{used}"),
                    &format!("{d}{a}{main}"),
                    &format!("{a}{d}{main}"),
                    clang,
                    gcc,
                ));
            }
        }
    }
    // The naming stays, and the first uses are exchanged. The variable
    // named may itself do nothing, and what it needs has the mark.
    for (kind, v, t, t_of) in [
        ("member", "N<1>::m", "int", "int"),
        ("address", "address<1>", "int*", "int*"),
        ("called", "called<1>", "int*", "int*"),
        ("constant", "constant<1>", "int*", "int*"),
        ("closure", "closure<1>", "Fn", "Fn"),
    ] {
        let fn_type = "using Fn = int (*)();\n";
        let h = format!("inline {t_of} h() {{ return {v}; }}\n");
        for (shape, d) in [("argument", argument(t, v)), ("initializer", initializer(t, v))] {
            all.push(image(
                &format!("exchanged-{shape}-{kind}"),
                &format!("{fn_type}{d}{h}{f}{main}"),
                &format!("{fn_type}{d}{f}{h}{main}"),
                (18, 33),
                (18, 18),
            ));
        }
    }
    // The first need is in the default argument in one image, and in
    // ordinary code in the other.
    for (kind, v, t) in [("member", "N<1>::m", "int"), ("address", "address<1>", "int*")] {
        let h = format!("inline {t} h() {{ return {v}; }}\n");
        for (shape, d) in [("argument", argument(t, v)), ("initializer", initializer(t, v))] {
            all.push(image(
                &format!("first-{shape}-{kind}"),
                &format!("{d}{f}{h}{main}"),
                &format!("{h}{f}{d}{main}"),
                (33, 18),
                (18, 18),
            ));
            // Right, and refused with the wrong ones: one gap, one entry.
            all.push(image(
                &format!("alone-{shape}-{kind}"),
                &format!("{d}{h}{f}{main}"),
                &format!("{h}{d}{f}{main}"),
                (18, 18),
                (18, 18),
            ));
        }
    }
    // The argument names a function whose body has the need. clang never
    // makes it, and orders the variables by the two functions after it.
    let g = "template <int I> int g() { return N<I>::m; }\n";
    let (d, h) = ("int w(int x = g<1>());\n", "inline int h() { return N<1>::m; }\n");
    all.push(image(
        "exchanged-argument-function",
        &format!("{g}{d}{h}{f}{main}"),
        &format!("{g}{d}{f}{h}{main}"),
        (18, 33),
        (18, 33),
    ));
    all
}

/// The initialiser of a constant-initialised variable, first needed in a
/// default argument, completes the class that defines `flag`: what it
/// changes is what a later declaration finds, and no order.
fn friends() -> Vec<Program> {
    let dep = "struct Tag { friend constexpr int flag(Tag); };\n\
        template <int I> struct Inj { int v = I; friend constexpr int flag(Tag) { return 1; } };\n\
        template <int> struct K {};\n\
        template <class X, class = K<1>> struct Def { static constexpr int v = 0; };\n\
        template <class X> struct Def<X, K<flag(X{})>> { static constexpr int v = 1; };\n\
        template <int I> inline int vt = Inj<I>{}.v;\n\
        template <int I> struct N { static inline int m = Inj<I>{}.v; };\n";
    let read = "int k = Def<Tag>::v;\n";
    let main = "int main() { return 7 + 43 * k; }\n";
    let mut all = Vec::new();
    for (kind, v) in [("template", "vt<1>"), ("member", "N<1>::m")] {
        for (shape, d) in [
            ("argument", format!("int w(int x = {v});\n")),
            ("initializer", format!("struct S {{ int h = {v}; }};\n")),
        ] {
            all.push(program(
                &format!("friend-{shape}-{kind}"),
                dep,
                &format!("{E}{d}{read}{main}"),
                Some(&format!("{E_MOVED}{read}{d}{main}")),
                (7, 7),
                (50, 7),
            ));
        }
    }
    all
}

/// Verifies the images of `programs` at every standard, one observer each,
/// in one run. The report, and how many observers there are.
fn verify(name: &str, programs: &[Program]) -> (Value, u64) {
    let f = Fixture::new(name);
    let (dir, dep) = (Fixture::text(&f.path("s")), Fixture::text(&f.path("dep")));
    let mut entries = Vec::new();
    for p in programs {
        f.write(&format!("dep/{}.h", p.name), &p.dep);
        let include = format!("#include \"{}.h\"\n", p.name);
        f.write(&format!("s/{}.cpp", p.name), &format!("{include}{}", p.pre));
        f.write(&format!("post/{}.cpp", p.name), &format!("{include}{}", p.post));
        for std in STANDARDS {
            entries.push(format!(
                "{{\"directory\": \"{dir}\", \"file\": \"{0}.cpp\", \"command\": \
                 \"clang++ -std={std} -I{dep} -c {0}.cpp\"}}",
                p.name
            ));
        }
    }
    (report(&f, &entries), entries.len() as u64)
}

/// The report of the images of `f`, compiled as `entries` say.
fn report(f: &Fixture, entries: &[String]) -> Value {
    f.write("cdb.json", &format!("[{}]\n", entries.join(",\n")));
    let plan = f.parse();
    f.write("reloc.txt", "relocate legacy => :: acme\n");
    let mut s = Vec::new();
    let img = image(f, &mut s);
    let mut args =
        vec!["declare", "--plan", &plan, "--store", "store", "--from", "reloc.txt", "--out"];
    args.extend(["d.decl", "--owned", "s", "--readonly", "dep"]);
    args.extend(&img);
    let out = f.slip(&args);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let mut args = img;
    args.extend(["--declared", "d.decl", "--limit", "1000"]);
    f.verify_report(&plan, &args).1
}

/// `(kind, observers, name, cause)` of each finding group.
fn found(report: &Value) -> Vec<(String, u64, String, String)> {
    let groups = get(report, "findings.groups").as_array().unwrap();
    let cause = |g: &Value| g.get("cause").and_then(Value::as_str).unwrap_or("").to_owned();
    groups
        .iter()
        .map(|g| {
            (
                str_at(g, "kind").to_owned(),
                u64_at(g, "observers"),
                str_at(g, "name").to_owned(),
                cause(g),
            )
        })
        .collect()
}

/// Every image of `programs` is refused, in every observer by a finding of
/// the effects unit whose kind starts with `kind`, whatever else is found.
fn refused(name: &str, programs: &[Program], kind: &str) {
    // One `declare` parses 64 observers at most.
    for (i, programs) in programs.chunks(20).enumerate() {
        let (report, n) = verify(&format!("{name}-{i}"), programs);
        let found = found(&report);
        for state in ["verified", "unchanged", "verified_by_outcome"] {
            assert_eq!(u64_at(&report, &format!("observers.{state}")), 0, "{state} {found:#?}");
        }
        let of_kind: u64 =
            found.iter().filter(|g| g.0.starts_with(kind) && g.2 == "<effects>").map(|g| g.1).sum();
        assert_eq!(of_kind, n, "{found:#?}");
    }
}

#[test]
fn an_image_that_changes_no_order_is_accepted() {
    let (report, n) = verify("effects-right", &right());
    assert_eq!(u64_at(&report, "observers.verified"), n, "{:#?}", found(&report));
}

/// The forwarder is a declaration of its own, found as `added` where it is
/// not declared, and in the gap before the variables: no other finding.
#[test]
fn a_forwarder_moves_no_instantiation() {
    let dep = format!("{NEXT}{CONST_X}");
    let rest = "int a = next();\ninline int f(legacy::E) { return X<int>::m; }\nint c = next();\n\
                int main() { return a * 16 + c * 4 + X<int>::m; }\n";
    let post = format!("{E_MOVED}namespace legacy {{ using acme::E; }}\n{rest}");
    let p = program("forwarder", &dep, &format!("{E}{rest}"), Some(&post), (45, 45), (30, 30));
    let (report, _) = verify("effects-forwarder", &[p]);
    let found = found(&report);
    assert!(found.iter().all(|g| g.0 == "added" && g.2.starts_with("legacy::")), "{found:#?}");
}

/// One header, and only the unit with a variable between the two functions
/// has another order.
#[test]
#[ignore = "WP-631: waits for the front end's record of instantiated variable definitions"]
fn a_shared_header_is_judged_in_each_unit() {
    let f = Fixture::new("effects-shared");
    f.write("dep/d.h", &candidate(CONST_X, NAMES_INT));
    let header = format!(
        "{E}inline int f1() {{ return hit(legacy::E{{}}); }}\n#ifdef BETWEEN\nint b = next();\n\
         #endif\ninline int f2() {{ return X<int>::m; }}\n"
    );
    f.write("s/h.h", &header);
    f.write("post/h.h", &header.replace("legacy", "acme"));
    let source = "#include \"d.h\"\n#include \"h.h\"\nint main() { return X<int>::m; }\n";
    f.both("right.cpp", source);
    f.both("wrong.cpp", &format!("#define BETWEEN\n{source}"));
    let (dir, dep) = (Fixture::text(&f.path("s")), Fixture::text(&f.path("dep")));
    let entry = |file: &str, std: &str| {
        format!(
            "{{\"directory\": \"{dir}\", \"file\": \"{file}\", \"command\": \
             \"clang++ -std={std} -I{dep} -c {file}\"}}"
        )
    };
    let entries: Vec<String> = STANDARDS
        .iter()
        .flat_map(|std| [entry("right.cpp", std), entry("wrong.cpp", std)])
        .collect();
    let report = report(&f, &entries);
    let found = found(&report);
    assert_eq!(u64_at(&report, "observers.verified"), 3, "{found:#?}");
    let refused = get(&report, "not_verified").as_array().unwrap();
    assert!(refused.iter().all(|o| str_at(o, "main").ends_with("wrong.cpp")), "{found:#?}");
    assert!(found.iter().all(|g| g.0 == "side_effect_moved"), "{found:#?}");
}

#[test]
#[ignore = "WP-631: waits for the front end's record of instantiated variable definitions"]
fn a_dropped_candidate_that_instantiates_a_variable_first() {
    refused("effects-candidates", &candidates(), "side_effect_moved");
}

#[test]
#[ignore = "WP-631: waits for the front end's record of instantiated variable definitions"]
fn a_first_need_moved_to_another_gap() {
    refused("effects-moves", &moves(), "side_effect_moved");
}

#[test]
#[ignore = "WP-631: waits for the front end's record, whose mark for a first need in a default \
            argument or default member initialiser is the finding"]
fn a_first_need_in_a_default_argument_has_no_known_place() {
    refused("effects-defaults", &defaults(), "side_effect_unplaced");
}

#[test]
#[ignore = "WP-631: waits for the front end's record, whose mark for an `extern template` is the \
            finding"]
fn an_extern_template_leaves_the_place_unknown() {
    refused("effects-extern", &extern_templates(), "side_effect_unplaced");
}

#[test]
#[ignore = "WP-631: waits for the finding on a friend that an instantiated class defines"]
fn a_constant_variable_whose_initialiser_defines_a_friend() {
    let programs = friends();
    let (report, n) = verify("effects-friends", &programs);
    let found = found(&report);
    let of_kind: u64 = found.iter().filter(|g| g.0 == "side_effect_unplaced").map(|g| g.1).sum();
    assert_eq!(of_kind, n, "{found:#?}");
}

/// Ordinary inline variables are in `<order>`, which needs no record. g++
/// initialises all variables in the order they are defined, clang the inline
/// ones first.
fn ordinary(name: &str, pre: &str, post: &str, clang: (u8, u8), gcc: (u8, u8)) -> Program {
    program(name, NEXT, pre, Some(post), clang, gcc)
}

const SPLIT: &str = "namespace legacy {\nstruct Y { static inline int im = next(); };\n\
    inline int iv = next();\nint c = next();\n}\n\
    int main() { return legacy::Y::im * 16 + legacy::iv * 4 + legacy::c; }\n";
const SPLIT_MAIN: &str = "int main() { return acme::Y::im * 16 + acme::iv * 4 + acme::c; }\n";
const Y: &str = "namespace acme {\nstruct Y { static inline int im = next(); };\n}\n";
const IV: &str = "namespace acme {\ninline int iv = next();\n}\n";
const C: &str = "namespace acme {\nint c = next();\n}\n";

fn ordinary_wrong() -> Vec<Program> {
    vec![
        ordinary(
            "member-moved",
            "namespace legacy {\nstruct Y { static inline int im = next(); };\nint c = next();\n}\n\
             int main() { return legacy::Y::im * 16 + legacy::c; }\n",
            "namespace acme {\nint c = next();\nstruct Y { static inline int im = next(); };\n}\n\
             int main() { return acme::Y::im * 16 + acme::c; }\n",
            (18, 18),
            (18, 33),
        ),
        ordinary(
            "variable-moved",
            "namespace legacy {\ninline int iv = next();\nint c = next();\ninline int jv = next();\n}\n\
             int main() { return legacy::iv * 16 + legacy::c * 4 + legacy::jv; }\n",
            "namespace acme {\ninline int jv = next();\nint c = next();\ninline int iv = next();\n}\n\
             int main() { return acme::iv * 16 + acme::c * 4 + acme::jv; }\n",
            (30, 45),
            (27, 57),
        ),
        ordinary("split-exchanged", SPLIT, &format!("{IV}{Y}{C}{SPLIT_MAIN}"), (27, 39), (27, 39)),
    ]
}

fn ordinary_right() -> Vec<Program> {
    vec![ordinary("split", SPLIT, &format!("{Y}{IV}{C}{SPLIT_MAIN}"), (27, 27), (27, 27))]
}

#[test]
fn an_ordinary_inline_variable_moved_over_another() {
    let (report, n) = verify("effects-ordinary", &ordinary_wrong());
    let found = found(&report);
    let order: u64 =
        found.iter().filter(|g| g.0 == "changed" && g.2 == "<order>").map(|g| g.1).sum();
    assert_eq!(order, n, "{found:#?}");
    let (report, n) = verify("effects-ordinary-split", &ordinary_right());
    assert_eq!(u64_at(&report, "observers.verified"), n, "{report:?}");
}

/// The exits written here, with both compilers at every standard.
#[test]
#[ignore = "needs clang++-19 and g++-14 by these names; run after a change of a program"]
fn the_exits_are_those_of_the_table() {
    let f = Fixture::new("effects-exits");
    let mut wrong = Vec::new();
    let all = [
        candidates(),
        moves(),
        right(),
        extern_templates(),
        defaults(),
        late_bodies::wrong(),
        late_bodies::right(),
        need_order::wrong(),
        need_order::right(),
        friends(),
        ordinary_wrong(),
        ordinary_right(),
    ];
    for p in all.iter().flatten() {
        for std in STANDARDS {
            for (compiler, want) in [("clang++-19", p.clang), ("g++-14", p.gcc)] {
                let run = |image: &str| {
                    let source = f.write("m.cpp", &format!("{}{image}", p.dep));
                    let exe = f.path("m");
                    let mut c = std::process::Command::new(compiler);
                    c.args([&format!("-std={std}"), "-w", "-o"]).arg(&exe).arg(source);
                    if !p.other.is_empty() {
                        c.arg(f.write("other.cpp", p.other));
                    }
                    let out = c.output().unwrap();
                    let errors = String::from_utf8_lossy(&out.stderr);
                    assert!(out.status.success(), "{} {compiler} {std}\n{errors}", p.name);
                    std::process::Command::new(&exe).status().unwrap().code()
                };
                let got = (run(&p.pre), run(&p.post));
                if got != (Some(i32::from(want.0)), Some(i32::from(want.1))) {
                    wrong.push(format!("{} {compiler} {std}: {got:?}, not {want:?}", p.name));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
