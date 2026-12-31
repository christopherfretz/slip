//! WP-1065, `spec/landed/edits/WP-1065.md`: `slip rename --kind enum`.
//!
//! In every program `@` marks a place where the renamed enumeration `T` is
//! named: the tree is the text with `T` there, and what a rename must write is
//! the text with `U`. A plain `T` or `U` names something else, and stays. Both
//! texts are compiled, linked and run by the reference compiler, and both
//! programs exit with 0, so a wrong mark is seen too.
use std::path::Path;

use super::{Out, Tree, last_state, oracle, proc, run_bounded};

type File = (&'static str, &'static str);

const ENUM: &[&str] = &["--kind", "enum"];
const CXX17: &str = "-std=c++17";
const CXX20: &str = "-std=c++20";

fn image(text: &str, name: &str) -> String {
    text.replace('@', name)
}

/// The files that are compiled: all but the headers.
fn units(files: &[File]) -> Vec<&'static str> {
    let source = |p: &&str| Path::new(p).extension().is_some_and(|e| e != "h");
    files.iter().map(|f| f.0).filter(source).collect()
}

/// The tree of `files` before the rename, read as `standard`.
fn tree(name: &str, standard: &str, files: &[File]) -> Tree {
    let t = Tree::new(&format!("wp1065-{name}"));
    for (path, text) in files {
        t.write(path, &image(text, "T"));
    }
    let dir = t.root.to_str().unwrap().to_owned();
    let row = |u: &&str| {
        format!(
            "{{\"directory\": \"{dir}\", \"file\": \"{u}\", \"command\": \
             \"clang++ {standard} -c {u}\"}}"
        )
    };
    let rows: Vec<String> = units(files).iter().map(row).collect();
    t.write("cdb.json", &format!("[\n{}\n]\n", rows.join(",\n")));
    t
}

/// `slip rename --from <from> --to U <more> --write` over the tree.
fn rename(t: &Tree, from: &str, more: &[&str]) -> Out {
    let plan = t.plan("store");
    let owned = t.path("src");
    let mut args = vec!["rename", "--plan", &plan, "--from", from, "--to", "U"];
    args.extend(["--owned", owned.to_str().unwrap(), "--store", "store", "--write"]);
    args.extend(more);
    t.slip(&args)
}

/// Compiles, links and runs what the tree holds: it must exit with 0.
fn builds(t: &Tree, name: &str, standard: &str, files: &[File]) {
    let mut c = oracle::oracle().link();
    c.env("TMPDIR", t.path("")).current_dir(t.path("")).args([standard, "-w", "-o", "m"]);
    c.args(units(files));
    let out = run_bounded(c);
    assert_eq!(out.code(), Some(0), "{name}: {out:?}");
    let ran = run_bounded(proc::built(&t.path("m")));
    assert_eq!(ran.code(), Some(0), "{name}: {ran:?}");
}

/// The rename of `from` is verified and writes exactly the marked places.
fn renamed_files(name: &str, from: &str, standard: &str, files: &[File]) -> Out {
    let t = tree(name, standard, files);
    builds(&t, name, standard, files);
    let out = rename(&t, from, ENUM);
    assert_eq!(last_state(&out), Some("verified"), "{name}: {out:?}");
    assert_eq!(out.code(), Some(0), "{name}: {out:?}");
    for (path, text) in files {
        assert_eq!(t.read(path), image(text, "U"), "{name}: {path}");
    }
    builds(&t, name, standard, files);
    out
}

/// [`renamed_files`] for programs of one file, the enumeration `from` in each.
fn renamed(from: &str, standard: &str, programs: &[(&str, &'static str)]) {
    for (name, text) in programs {
        renamed_files(name, from, standard, &[("src/a.cpp", text)]);
    }
}

/// The program builds, the rename ends with status 1 and each of `lines`, and
/// nothing is written.
fn not_written(
    name: &str,
    from: &str,
    standard: &str,
    more: &[&str],
    text: &'static str,
    lines: &[&str],
) -> Out {
    let files = [("src/a.cpp", text)];
    let t = tree(name, standard, &files);
    builds(&t, name, standard, &files);
    let before = t.snapshot();
    let out = rename(&t, from, more);
    for line in lines {
        assert!(out.has_line(line), "{name}: no line `{line}`: {out:?}");
    }
    assert_eq!(out.code(), Some(1), "{name}: {out:?}");
    assert_eq!(t.snapshot(), before, "{name}");
    out
}

/// §2: an unscoped enumeration at namespace scope, in every place that names it.
/// The enumerators keep their names, with the qualifier and without.
#[test]
fn wp1065_an_unscoped_enumeration_in_every_place() {
    renamed(
        "n::T",
        CXX17,
        &[
            (
                "places",
                "namespace n {\nenum @ : int;\nenum @ : int { A, B = 4 };\nenum @ later(enum @ x);\n\
                 enum @ later(enum @ x) { return x; }\nstruct S { @ held; enum @ other; @ get() const; };\n\
                 @ S::get() const { return held; }\ntypedef @ Al; using Au = @;\n}\n\
                 template <class X> struct V { X x; };\ntemplate <n::@ E> int value() { return E; }\n\
                 int take(n::@ e, const n::@& r, n::@* p) { return e + r + *p; }\n\
                 int main() {\n  n::@ e = n::A; enum n::@ f = n::@::B; ::n::@ g = ::n::@::A;\n  \
                 V<n::@> v{(n::@)0}; n::S s{n::A, n::@::A};\n  \
                 int k = static_cast<n::@>(1) - 1 + n::@(0) + n::@{} + sizeof(n::@) - sizeof(int);\n  \
                 switch (e) { case n::@::A: break; case n::B: return 1; }\n  \
                 n::Al al = n::A; n::Au au = al; auto l = [](n::@ q) -> n::@ { return q; };\n  \
                 n::@ (*fp)(n::@) = n::later; n::@ many[2] = {}; alignas(n::@) char c = 0;\n  \
                 using n::@; @ u = @::A;\n  \
                 return take(e, g, &e) + v.x + s.get() + k + al + au + l(u) + fp(u) + many[1] + c\n    \
                 + f - 4 + value<n::@::B>() - 4 + noexcept(n::@()) - 1;\n}\n",
            ),
            // The name is declared by the elaborated type, or by nothing but the
            // definition; a global one has no scope to leave out.
            (
                "used-by-name",
                "namespace n { enum @ { A }; }\nnamespace m { using n::@; using n::A; @ t = A; }\n\
                 using namespace m;\nint main() { @ x = @::A; return x + m::@::A + m::t; }\n",
            ),
            (
                "in-templates",
                "namespace n { enum @ { A, B }; }\ntemplate <class X> struct W { static int k(X) { return 1; } };\n\
                 template <> struct W<n::@> { static int k(n::@ e) { return e; } };\n\
                 template <class X = n::@> int f(X x = n::@::A) { n::@ e = n::@::A; return e + x; }\n\
                 template <class X> int g(X) { return 1; }\ntemplate <> int g(n::@) { return 0; }\n\
                 int main() { return W<n::@>::k(n::A) + f() + g(n::A); }\n",
            ),
            (
                "more-types",
                "namespace n { enum @ : unsigned char { A, B }; inline @ operator|(@ a, @ b) { return @(int(a) | b); } }\n\
                 struct S { n::@ bits : 3; operator n::@() const { return n::A; } explicit S(n::@ e = n::@::A) : bits(e) {} };\n\
                 template <class T> struct H { static constexpr int v = 1; };\n\
                 template <> struct H<n::@> { static constexpr int v = 0; };\n\
                 template <class... X> int count() { return sizeof...(X); }\n\
                 struct Z : H<n::@> { };\nextern n::@ ext; n::@ ext = n::A;\n\
                 int main() {\n  try { throw n::@::A; } catch (const n::@ &e) { if (e) return 1; } catch (...) { return 2; }\n  \
                 n::@* p = new n::@(n::@::A); int r = *p; delete p; S s; n::@ c = s.operator n::@();\n  \
                 return r + c + Z::v + count<n::@, n::@>() - 2 + (n::A | n::A) + ext;\n}\n",
            ),
            // `p->~T()` of an enumeration calls nothing, and names it.
            (
                "pseudo-destructor",
                "namespace n { enum @ { A }; }\n\
                 int main() { n::@ e = n::A; n::@* p = &e; using n::@; p->~@(); p->n::@::~@(); return *p; }\n",
            ),
            (
                "out-of-its-namespace",
                "namespace n { enum @ : short; int size(); }\nenum n::@ : short { A };\n\
                 int n::size() { return sizeof(@); }\nint main() { return n::size() - 2 + n::@::A; }\n",
            ),
        ],
    );
    renamed("T", CXX17, &[("global", "enum @ { A };\nint main() { ::@ e = @::A; return e; }\n")]);
}

/// §2: a scoped enumeration, by its enumerators and by `using enum`.
#[test]
fn wp1065_a_scoped_enumeration_and_using_enum() {
    renamed(
        "n::T",
        CXX20,
        &[
            (
                "scoped",
                "namespace n { enum class @; enum class @ { A, B }; enum struct @ : int;\n\
                 constexpr int of(@ e) { return static_cast<int>(e); } }\n\
                 int main() { n::@ e{}; switch (e) { case n::@::A: break; default: return 1; }\n\
                 return of(e) + of(n::@::B) - 1 + (e != n::@::A) + int(n::@{0}); }\n",
            ),
            (
                "using-enum",
                "namespace n { enum class @ { A, B };\nint near(@ e) { using enum @; return e == B; } }\n\
                 namespace m { using enum n::@; int i = int(A); }\n\
                 struct S { using enum ::n::@; int g() { return int(A); } };\n\
                 int f(n::@ e) { using enum n::@; switch (e) { case A: return 0; case B: return 2; }\n\
                 return 3; }\n\
                 int main() { return f(n::@::A) + n::near(n::@::A) + m::i + S().g() + int(S::A); }\n",
            ),
            // The alias keeps its name, and its enumeration is renamed.
            (
                "using-enum-alias",
                "namespace n { enum class @ { A }; using Al = @; }\n\
                 int main() { using enum n::Al; return int(A); }\n",
            ),
        ],
    );
}

/// §2: an enumeration in a class, named from outside and inside.
#[test]
fn wp1065_an_enumeration_in_a_class() {
    renamed(
        "n::C::T",
        CXX17,
        &[
            (
                "member",
                "namespace n { struct C { enum @ { A, B }; @ held = A; @ get() const; int k(@ e = @::A) { return e; }\n\
                 enum class Other { T }; }; C::@ C::get() const { @ e = held; return e; } }\n\
                 struct D : n::C { @ mine = A; D::@ too = D::@::A; };\n\
                 int main() { n::C c; n::C::@ e = n::C::@::A; enum n::C::@ f = n::C::A; D d;\n\
                 return c.get() + e + f + c.k() + d.mine + d.too + D::@::A + c.@::A + int(n::C::Other::T); }\n",
            ),
            (
                "member-opaque",
                "namespace n { class C { enum class @ : int; friend int f(); public: static int g(); };\n\
                 enum class C::@ : int { A }; int C::g() { return int(@::A); }\n\
                 int f() { return int(C::@::A); } }\nint main() { return n::f() + n::C::g(); }\n",
            ),
        ],
    );
}

/// §2: the opaque declaration in one header, the definition in another, two
/// readers of which one sees the first alone.
#[test]
fn wp1065_an_opaque_declaration_in_another_header() {
    let out = renamed_files(
        "opaque",
        "n::T",
        CXX17,
        &[
            ("src/fwd.h", "#pragma once\nnamespace n { enum class @ : int; int of(@ e); }\n"),
            ("src/def.h", "#pragma once\nnamespace n { enum class @ : int { A, B }; }\n"),
            (
                "src/a.cpp",
                "#include \"fwd.h\"\n#include \"def.h\"\n\
                 int n::of(n::@ e) { return e == @::A ? 0 : 1; }\nint b();\nint main() { return b(); }\n",
            ),
            ("src/b.cpp", "#include \"fwd.h\"\nint b() { n::@ e{}; return n::of(e); }\n"),
        ],
    );
    assert!(out.value("verify:").unwrap().starts_with("verified 2, "), "{out:?}");
}

/// §2: a name in a macro argument is edited and one in a macro body refuses, as for a
/// class.
#[test]
fn wp1065_a_place_in_a_macro() {
    renamed(
        "n::T",
        CXX17,
        &[(
            "macro-argument",
            "#define ID(x) x\n#define DECL(E, X) enum E { X }\n#define CASE(x) case x: break\n\
             namespace n { DECL(@, A); }\n\
             int main() { ID(n::@) e = ID(n::@::A); switch (e) { CASE(n::@::A); } return e; }\n",
        )],
    );
    for (kind, head) in [("class", "struct @ { };"), ("enum", "enum @ { A };")] {
        let text: &'static str = match kind {
            "class" => {
                "namespace n { struct @ { }; }\n#define MK n::@ a\n\
                 int main() { MK; (void)a; return 0; }\n"
            }
            _ => {
                "namespace n { enum @ { A }; }\n#define MK n::@ a\n\
                 int main() { MK; (void)a; return 0; }\n"
            }
        };
        assert!(text.contains(head));
        let lines = ["state refused", "refusal site_refused macro_body: "];
        let name = format!("macro-body-{kind}");
        let out = not_written(&name, "n::T", CXX17, &["--kind", kind], text, &lines);
        assert!(out.stdout.contains(" in macro MK "), "{out:?}");
    }
    not_written(
        "macro-pasted",
        "n::Tag",
        CXX17,
        ENUM,
        "#define CAT(a, b) a##b\nnamespace n { enum Tag { A }; }\n\
         int main() { n::CAT(Ta, g) e = n::A; return e; }\n",
        &["state refused", "refusal site_refused pasted: "],
    );
}

/// §3: a scope of the enumeration has the new name, or one of a use has it.
#[test]
fn wp1065_the_new_name_is_taken() {
    for (name, there) in [
        ("function", "namespace n { enum @ { A }; int U(); }\n"),
        ("variable", "namespace n { enum @ { A }; int U = 0; }\n"),
        ("namespace", "namespace n { enum @ { A }; namespace U { } }\n"),
        ("class", "namespace n { enum @ { A }; struct U { }; }\n"),
        // Of an unscoped enumeration the enumerators are names of the scope.
        ("own-enumerator", "namespace n { enum @ { A, U }; }\n"),
        ("macro", "#define U 1\nnamespace n { enum @ { A }; }\n"),
    ] {
        let text = format!("{there}int main() {{ n::@ e = n::A; return e; }}\n");
        let text: &'static str = Box::leak(text.into_boxed_str());
        let lines = ["state refused", "refusal name_taken: n::T "];
        not_written(&format!("taken-{name}"), "n::T", CXX17, ENUM, text, &lines);
    }
    // An enumerator of the scoped enumeration is in no scope of its name.
    renamed(
        "n::T",
        CXX17,
        &[(
            "scoped-enumerator-of-the-new-name",
            "namespace n { enum class @ { A, U }; }\nint main() { return int(n::@::A) + int(n::@::U) - 1; }\n",
        )],
    );
    // The scope of a use has it: the name does not lead to the enumeration.
    for (name, text) in [
        (
            "using-scope-namespace",
            "namespace n { enum @ { A }; }\n\
             int f() { namespace U = n; using n::@; @ e = U::A; return e; }\nint main() { return f(); }\n",
        ),
        (
            "using-scope-variable",
            "namespace n { enum @ { A }; }\n\
             int main() { using n::@; int U = 0; @ e = n::A; return e + U; }\n",
        ),
        (
            "using-scope-other-namespace",
            "namespace n { enum @ { A }; }\nnamespace m { namespace U { int x = 0; } using n::@; @ e = n::A; }\n\
             int main() { return m::e + m::U::x; }\n",
        ),
    ] {
        not_written(name, "n::T", CXX17, ENUM, text, &["state "]);
    }
}

/// §2: what spells the name and is another entity stays.
#[test]
fn wp1065_what_is_no_name_of_the_enumeration_stays() {
    renamed(
        "n::T",
        CXX17,
        &[
            (
                "enumerator-of-the-old-name",
                "namespace n { enum @ { A }; enum class X { T, B }; struct S { enum { T = 2 }; }; }\n\
                 namespace m { enum Y { T = 1 }; enum class Z { T }; }\n\
                 int main() { n::@ e = n::@::A; return e + int(n::X::T) + n::S::T - 2 + m::T - 1 + int(m::Z::T); }\n",
            ),
            (
                "another-enumeration",
                "namespace n { enum @ { A }; int f() { enum T { L }; T t = L; return t; } }\n\
                 namespace m { enum class T { A }; }\n\
                 int main() { return n::@::A + int(m::T::A) + n::f(); }\n",
            ),
            (
                "enumerator-and-member-of-the-new-name",
                "namespace n { enum @ { A }; struct S { int U; }; enum class X { U }; }\n\
                 int main() { n::S s{0}; return s.U + n::@::A + int(n::X::U); }\n",
            ),
        ],
    );
}

/// §3: a typedef that names an unnamed enumeration is an alias, no enumeration: the
/// request is refused, as that of a class by such a name is.
#[test]
fn wp1065_a_typedef_of_an_unnamed_enumeration_is_no_target() {
    let lines = ["state refused", "refusal subject_unsupported: n::T "];
    not_written(
        "typedef-enum",
        "n::T",
        CXX17,
        ENUM,
        "namespace n { typedef enum { A } @; }\nint main() { n::@ e = n::A; return e; }\n",
        &lines,
    );
    not_written(
        "typedef-class",
        "n::T",
        CXX17,
        &["--kind", "class"],
        "namespace n { typedef struct { int v; } @; }\nint main() { return n::@{0}.v; }\n",
        &lines,
    );
    not_written(
        "typedef-of-its-own-name",
        "n::T",
        CXX17,
        ENUM,
        "namespace n { typedef enum @ { A } @; }\nint main() { n::@ e = n::A; return e; }\n",
        &lines,
    );
}

/// §1: the kind is asked for by its word alone. A request without it is refused, and
/// says which word to use.
#[test]
fn wp1065_the_kind_is_asked_for_by_its_word() {
    const ONE: &str = "namespace n { enum @ { A }; }\nint main() { n::@ e = n::A; return e; }\n";
    const SAID: &str = ": an enumeration is renamed under the kind `enum` alone";
    let lines = ["state refused", "refusal subject_unsupported: n::T "];
    for (name, more) in [
        ("none", &[][..]),
        ("class", &["--kind", "class"]),
        ("function", &["--kind", "function"]),
        ("variable", &["--kind", "variable"]),
        ("namespace", &["--kind", "namespace"]),
    ] {
        let out = not_written(&format!("kind-{name}"), "n::T", CXX17, more, ONE, &lines);
        let note = |l: &str| l.starts_with("report note: ") && l.contains(SAID);
        assert!(out.stdout.lines().any(note), "{name}: {out:?}");
    }
    // The word takes in nothing else, and says nothing of an enumeration then.
    for (name, text) in [
        ("a-class", "namespace n { struct @ { int v; }; }\nint main() { return n::@{0}.v; }\n"),
        ("a-function", "namespace n { int @() { return 0; } }\nint main() { return n::@(); }\n"),
        // A function hides the enumeration of its name, and both are seeds.
        (
            "beside-a-function",
            "namespace n { enum @ { A }; int @() { return A; } }\nint main() { return n::@(); }\n",
        ),
    ] {
        let line = ["state refused", "refusal subject_unsupported: n::T"];
        let out = not_written(name, "n::T", CXX17, ENUM, text, &line);
        assert!(!out.stdout.contains(SAID), "{name}: {out:?}");
    }
    let text = "namespace n { enum { @ }; }\nint main() { return n::@; }\n";
    let lines = ["state refused", "refusal no_subject (0 observer(s))"];
    not_written("an-enumerator", "n::T", CXX17, ENUM, text, &lines);
}

/// §4: what the rename does not decide is not written.
#[test]
fn wp1065_refused_by_the_verification() {
    // A dependent name of a type, as for a class (WP-944 §4).
    not_written(
        "dependent-type-name",
        "n::O::T",
        CXX17,
        ENUM,
        "namespace n { struct O { enum @ { A }; }; }\n\
         template <class X> int k() { typename X::@ t = X::A; return t; }\n\
         int main() { return k<n::O>(); }\n",
        &["state not_verified"],
    );
}

/// §2: a member of a class template is one enumeration for every specialization.
#[test]
fn wp1065_an_enumeration_in_a_class_template() {
    renamed(
        "n::O::T",
        CXX17,
        &[
            (
                "template-member",
                "namespace n { template <class X> struct O { enum @ { A, B }; @ e = A; int f(@ q) { return q + @::A; }\n\
                 @ g(); }; template <class X> typename O<X>::@ O<X>::g() { return e; } }\n\
                 int main() { n::O<int> o; n::O<int>::@ x = n::O<int>::@::A; return o.f(x) + o.g() + n::O<char>::@::A; }\n",
            ),
            (
                "template-member-opaque",
                "namespace n { template <class X> struct O { enum class @ : int; static int f(@ q) { return int(q); } };\n\
                 template <class X> enum class O<X>::@ : int { A, B }; }\n\
                 int main() { return n::O<int>::f(n::O<int>::@::A); }\n",
            ),
            (
                "template-member-specialized",
                "namespace n { template <class X> struct O { enum class @ : int { A }; };\n\
                 template <> enum class O<int>::@ : int { A, C }; }\n\
                 int main() { return int(n::O<int>::@::A) + int(n::O<char>::@::A) + int(n::O<int>::@::C) - 1; }\n",
            ),
        ],
    );
}
