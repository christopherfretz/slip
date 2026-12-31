//! WP-1065, `spec/landed/edits/WP-1065.md`: `slip rename --kind enum`.
//!
//! In every program `@` marks a place where the renamed enumeration `T` is
//! named: the tree is the text with `T` there, and what a rename must write is
//! the text with `U`. A plain `T` or `U` names something else, and stays. Both
//! texts are compiled, linked and run by the reference compiler, and both
//! programs exit with 0, so a wrong mark is seen too.
use std::path::Path;

use super::{Out, Tree, last_state, oracle, proc, run_bounded};

type File<'a> = (&'static str, &'a str);

const ENUM: &[&str] = &["--kind", "enum"];
const CXX17: &str = "-std=c++17";
const CXX20: &str = "-std=c++20";

fn image(text: &str, name: &str) -> String {
    text.replace('@', name)
}

/// The files that are compiled: all but the headers.
fn units(files: &[File<'_>]) -> Vec<&'static str> {
    let source = |p: &&str| Path::new(p).extension().is_some_and(|e| e != "h");
    files.iter().map(|f| f.0).filter(source).collect()
}

/// The tree of `files` before the rename, read as `standard`.
fn tree(name: &str, standard: &str, files: &[File<'_>]) -> Tree {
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
    rename_to(t, from, "U", more)
}

fn rename_to(t: &Tree, from: &str, to: &str, more: &[&str]) -> Out {
    let plan = t.plan("store");
    let owned = t.path("src");
    let mut args = vec!["rename", "--plan", &plan, "--from", from, "--to", to];
    args.extend(["--owned", owned.to_str().unwrap(), "--store", "store", "--write"]);
    args.extend(more);
    t.slip(&args)
}

/// Compiles, links and runs what the tree holds: it must exit with 0.
fn builds(t: &Tree, name: &str, standard: &str, files: &[File<'_>]) {
    let mut c = oracle::oracle().link();
    c.env("TMPDIR", t.path("")).current_dir(t.path("")).args([standard, "-w", "-o", "m"]);
    c.args(units(files));
    let out = run_bounded(c);
    assert_eq!(out.code(), Some(0), "{name}: {out:?}");
    let ran = run_bounded(proc::built(&t.path("m")));
    assert_eq!(ran.code(), Some(0), "{name}: {ran:?}");
}

/// The rename of `from` is verified and writes exactly the marked places.
fn renamed_files(name: &str, from: &str, standard: &str, files: &[File<'_>]) -> Out {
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
            (
                "more-places",
                r#"void *operator new(decltype(sizeof(0)), void *p, int) { return p; }
namespace n { enum class [[nodiscard]] @ : int { A, B = 4, C [[deprecated("T")]] = B }; }
using n::@::A;
namespace k { using n::@; using @::B; }
struct S { using n::@::B; int w : int(n::@::B); int arr[int(n::@::B)]; alignas(int(n::@::B)) int z; };
template <class X> struct V { X x{}; }; template struct V<n::@>; extern template struct V<const n::@*>;
template <template <n::@> class X> struct TT { X<n::@::A> x; }; template <n::@ E> struct I { static constexpr int v = int(E); };
int g(n::@) { return 0; }
int old(enum n::@ *p, enum n::@ (*q)[2]) { return int(*p) + int((*q)[0]) + int((enum n::@)0) + sizeof(enum n::@) - 4; }
decltype(n::@::A) dt = decltype(n::@::B)::A;
template <class X> requires (static_cast<int>(n::@::A) == 0) int r(X) { if constexpr (n::@::A == A) return 0; else return 1; }
int main() {
  n::@ e = A, two[2] = {n::@::A, A}; asm("" : : "i"(n::@::A)); alignas(4) char buf[4]; n::@ *p = new (static_cast<void *>(buf), 0) n::@(n::@::A);
  TT<I> t; auto [x, y] = two; if (n::@ i = n::@::A; i != A) return 1; while (n::@(1) == A) {}
  return old(&e, &two) + g(e) + int(dt) + r(e) + t.x.v + int(*p) + int(k::B) - 4 + int(S::B) - 4 + int(V<n::@>().x) + int(x) + int(y);
}
"#,
            ),
            (
                "more-types",
                r#"namespace n { enum class @ : int { A, B, C }; constexpr @ operator~(@ t) { return @(~int(t)); } }
template <class X, n::@ V = n::@::A> concept Is = requires(X x) { static_cast<n::@>(x); requires V == n::@::A; };
template <class X> struct Box { X x; };
Box(n::@) -> Box<n::@>;
template <> struct Box<n::@*> { n::@ *x; };
struct [[deprecated("n::T")]] Old { __underlying_type(n::@) u; decltype(n::@::A) d; };
auto lam = []<n::@ V>(n::@ t = V) { return int(t); };
template <n::@... Vs> constexpr int sum = (int(Vs) + ... + 0);
constexpr bool has = Is<n::@>;
int all() { int r = 0; n::@ both[] = {n::@::A, n::@::B}; for (n::@ t : both) r += int(t); return r; }
struct Fr { friend n::@ fr(n::@); friend enum n::@ gr(Fr); };
int main() {
  Box b{n::@::B}; Box<n::@*> q{&b.x};
  static_assert(sizeof(n::@) == 4 && has && alignof(n::@) == 4);
  auto t = n::@{}; t = reinterpret_cast<n::@&>(b.x); const auto &z = const_cast<const n::@&>(t);
  return int(*q.x) - 1 + sum<n::@::A, n::@::B> - 1 + all() - 1 + lam.operator()<n::@::A>() + int(z) - 1;
}
"#,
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
            // A using-declaration in a derived class; `n::T` is another one.
            (
                "member-using",
                r"namespace n { enum T { A, B = sizeof(int) }; inline namespace v1 { enum W { Z }; } namespace { enum H { K }; }
struct C { protected: enum @ { L }; }; struct D : C { using C::@; @ t = L; }; }
struct E : n::D { @ u = @::L; n::C::@ *p = nullptr; };
int main() { return E().u + n::D().t + n::T::A + n::D::@::L; }
",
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
    // The body has the qualifier, the argument the name.
    renamed(
        "n::T",
        CXX17,
        &[(
            "macro-qualifier",
            r"#define FULL(ns, t, e) ns::t::e
#define TY(t) n::t
#define DROP(x)
namespace n { enum class @ { A }; }
int main() {  return int(FULL(n, @, A)) + int(TY(@){}); }
",
        )],
    );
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
    // A using-declaration declares the name in its scope too.
    let text = r"namespace n { enum @ { A }; }
namespace m { namespace U { int x = 0; } using n::@; @ e = n::A; }
int main() { return m::e + m::U::x; }
";
    let lines = ["state refused", "refusal name_taken: m::T "];
    not_written("using-scope-namespace", "n::T", CXX17, ENUM, text, &lines);
    // A nearer declaration of the new name: a use would not find the enumeration.
    for (name, text) in [
        (
            "block-namespace",
            r"namespace n { enum @ { A }; }
int f() { namespace U = n; using n::@; @ e = U::A; return e; }
int main() { return f(); }
",
        ),
        (
            "block-variable",
            r"namespace n { enum @ { A }; }
int main() { using n::@; int U = 0; @ e = n::A; return e + U; }
",
        ),
        (
            "data-member",
            r"namespace n { enum @ { A }; struct S { int U = 3; @ f() { return @::A; } int g() { return U; } }; }
int main() { return n::S().f() + n::S().g() - 3; }
",
        ),
    ] {
        let lines = [
            "state accepted",
            "state not_verified",
            "verify: verified 0, unchanged 0, mismatch 0, not_parsed 1, ",
        ];
        not_written(name, "n::T", CXX17, ENUM, text, &lines);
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
    // Another entity that the kind of the request does not take: nothing is said.
    let text = "namespace n { struct @ { int v; }; }\nint main() { return n::@{0}.v; }\n";
    let more = ["--kind", "function"];
    let out = not_written("class-as-function", "n::T", CXX17, &more, text, &lines);
    assert!(!out.stdout.contains(SAID), "{out:?}");
    let text = "namespace n { enum { @ }; }\nint main() { return n::@; }\n";
    let lines = ["state refused", "refusal no_subject (0 observer(s))"];
    not_written("an-enumerator", "n::T", CXX17, ENUM, text, &lines);
    // Nothing outside a function can name what is declared in it.
    let text = "int main() { enum @ { A }; @ t = A; return t; }\n";
    not_written("in-a-function", "T", CXX17, ENUM, text, &lines);
}

/// §4: a dependent name of the enumeration, and an operand of `#`: edited, and not
/// verified, as for a class.
#[test]
fn wp1065_refused_by_the_verification() {
    const O: &str = "namespace n { struct O { enum @ { A }; }; }\n";
    let mismatch = "verify: verified 0, unchanged 0, mismatch 1, ";
    for (name, text, line) in [
        (
            "dependent-type",
            "template <class X> int k() { typename X::@ t = X::A; return t; }\n\
             int main() { return k<n::O>(); }\n",
            mismatch,
        ),
        (
            "dependent-qualifier",
            "template <class X> int k() { return X::@::A; }\nint main() { return k<n::O>(); }\n",
            mismatch,
        ),
        (
            "dependent-using",
            "template <class X> struct P : X { using typename X::@; @ t = X::A; };\n\
             int main() { return P<n::O>().t; }\n",
            "residue: dependent 1, ",
        ),
    ] {
        let text: &'static str = Box::leak(format!("{O}{text}").into_boxed_str());
        not_written(name, "n::O::T", CXX17, ENUM, text, &["state not_verified", line]);
    }
    not_written(
        "operand-of-hash",
        "n::T",
        CXX17,
        ENUM,
        "#define BOTH(x) x v = n::A; const char *s = #x;\nnamespace n { enum @ { A }; }\n\
         int main() { BOTH(n::@) return v + (s[0] != 'n'); }\n",
        &["state not_verified", mismatch],
    );
}

/// §4: an enumeration that a file declares which is not owned.
#[test]
fn wp1065_an_enumeration_in_a_read_only_file() {
    let files = [
        ("dep/e.h", "#pragma once\nnamespace n { enum @ { A }; }\n"),
        ("src/a.cpp", "#include \"../dep/e.h\"\nint main() { n::@ e = n::A; return e; }\n"),
    ];
    let t = tree("read-only", CXX17, &files);
    let before = t.snapshot();
    let out = rename(&t, "n::T", ENUM);
    assert!(out.has_line("refusal subject_read_only: n::T "), "{out:?}");
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert_eq!(t.snapshot(), before);
}

/// §3: beside the headers of the standard library the keys do not decide the reader,
/// and the records of the two names do. (At C++20 a directive of the compiler's own
/// has the words `T` and `U`, so the names are longer here.)
#[test]
fn wp1065_beside_the_standard_library() {
    const TEXT: &str = r#"#include <string>
#include <vector>
#include <map>
namespace n { enum @ { A, B }; struct S { @ held = A; @ get() const { return @(held); } }; }
template <class X> struct V { X x; X get() { return x; } };
int f(n::@ e) { switch (e) { case n::@::A: return 0; case n::B: return 1; } return 9; }
int main() {
  std::vector<n::@> v{n::A, n::@::B}; std::map<n::@, std::string> m; m[n::@::A] = "x";
  V<n::@> w{n::@::A}; int r = 0; for (n::@ t : v) r += f(t);
  return r - 1 + int(m.size()) - 1 + w.get() + n::S().get() + f(static_cast<n::@>(0));
}
"#;
    for standard in [CXX17, CXX20] {
        let t =
            tree(&format!("std{standard}"), standard, &[("src/a.cpp", &TEXT.replace('@', "Conv"))]);
        let out = rename_to(&t, "n::Conv", "Conv_old", ENUM);
        assert_eq!(last_state(&out), Some("verified_by_outcome"), "{out:?}");
        assert_eq!(t.read("src/a.cpp"), image(TEXT, "Conv_old"));
        builds(&t, standard, standard, &[("src/a.cpp", TEXT)]);
    }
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
