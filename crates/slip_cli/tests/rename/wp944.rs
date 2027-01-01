//! WP-944, `spec/edits.md` §9.1 and §9.3: `slip rename` of a class, a struct
//! or a union.
//!
//! In every program `@` marks a place where the renamed class `T` is named:
//! the tree is the text with `T` there, and what a rename must write is the
//! text with `U`. A plain `T` or `U` names something else, and stays. Both
//! texts are compiled and linked by the reference compiler, and both programs
//! exit with 0, so a wrong mark is seen too.
use std::path::Path;

use super::{Out, Tree, oracle, proc, run_bounded};

type File = (&'static str, &'static str);

fn image(text: &str, name: &str) -> String {
    text.replace('@', name)
}

/// The files that are compiled: all but the headers.
fn units(files: &[File]) -> Vec<&'static str> {
    files
        .iter()
        .map(|f| f.0)
        .filter(|p| Path::new(p).extension().is_some_and(|e| e != "h"))
        .collect()
}

/// The tree of `files` before the rename.
fn tree(name: &str, files: &[File]) -> Tree {
    let t = Tree::new(&format!("wp944-{name}"));
    for (path, text) in files {
        t.write(path, &image(text, "T"));
    }
    t.db(&units(files));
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
fn builds(t: &Tree, name: &str, files: &[File]) {
    let mut c = oracle::oracle().link();
    c.env("TMPDIR", t.path("")).current_dir(t.path("")).args(["-std=c++17", "-w", "-o", "m"]);
    c.args(units(files));
    let out = run_bounded(c);
    assert_eq!(out.code(), Some(0), "{name}: {out:?}");
    let ran = run_bounded(proc::built(&t.path("m")));
    assert_eq!(ran.code(), Some(0), "{name}: {ran:?}");
}

/// The rename of `from` is verified and writes exactly the marked places.
fn renamed_files(name: &str, from: &str, more: &[&str], files: &[File]) -> Out {
    let t = tree(name, files);
    builds(&t, name, files);
    let out = rename(&t, from, more);
    assert!(out.has_line("state verified"), "{name}: {out:?}");
    assert!(!out.has_line("state verified_"), "{name}: {out:?}");
    assert_eq!(out.code(), Some(0), "{name}: {out:?}");
    for (path, text) in files {
        assert_eq!(t.read(path), image(text, "U"), "{name}: {path}");
    }
    builds(&t, name, files);
    out
}

/// [`renamed_files`] for programs of one file, the class `from` in each.
fn renamed(from: &str, programs: &[(&str, &'static str)]) {
    for (name, text) in programs {
        renamed_files(name, from, &["--kind", "class"], &[("src/a.cpp", text)]);
    }
}

/// The program builds, the rename ends with each of `lines`, and nothing is
/// written.
fn not_written(name: &str, from: &str, more: &[&str], text: &'static str, lines: &[&str]) -> Out {
    let files = [("src/a.cpp", text)];
    let t = tree(name, &files);
    builds(&t, name, &files);
    let before = t.snapshot();
    let out = rename(&t, from, more);
    for line in lines {
        assert!(out.has_line(line), "{name}: no line `{line}`: {out:?}");
    }
    assert_eq!(out.code(), Some(1), "{name}: {out:?}");
    assert_eq!(t.snapshot(), before, "{name}");
    out
}

const CLASS: &[&str] = &["--kind", "class"];

/// The brief's first test: every way a program of several files names a
/// class.
#[test]
fn wp944_a_struct_in_several_files() {
    renamed_files(
        "files",
        "n::T",
        CLASS,
        &[
            (
                "src/t.h",
                "#pragma once\nnamespace n {\nstruct @ {\n  @();\n  explicit @(int v);\n  \
                 @(const @&) = default;\n  ~@();\n  static @ make();\n  int get() const;\n  \
                 operator int() const { return x; }\n  @& self() { return *this; }\n  \
                 @* next = nullptr;\n  int x = 0;\n};\n}\n",
            ),
            (
                "src/fwd.h",
                "#pragma once\nnamespace n { struct @; @* pass(@*);\n\
                 class Q { friend struct @; friend @; int q = 1; }; }\n",
            ),
            (
                "src/a.cpp",
                "#include \"fwd.h\"\n#include \"t.h\"\nn::@::@() : x(1) {}\n\
                 n::@::@(int v) : @() { x = v; }\nn::@::~@() {}\n\
                 n::@ n::@::make() { return @(3); }\nint n::@::get() const { return x; }\n\
                 namespace n { @* pass(@* t) { return t; } }\n",
            ),
            (
                "src/b.cpp",
                "#include \"t.h\"\n#include \"fwd.h\"\ntemplate <class X> struct V { X x; };\n\
                 struct D : n::@ { D() : n::@(4) {} D(int) : @(5) {} n::@ m; };\n\
                 template <class X> int tpl(X& x) { return x.get(); }\n\
                 template <class X> int ref(X*&) { return 1; }\n\
                 int main() {\n  V<n::@> v; n::@* p = new n::@(2); struct n::@ e;\n  \
                 n::@* arr = new n::@[2];\n  int s = sizeof(n::@) - sizeof(struct n::@);\n  \
                 p->~@(); ::operator delete(p); delete[] arr;\n  n::@ t = n::@::make();\n  \
                 auto l = [](n::@ q) -> n::@ { return q; };\n  \
                 using n::@; @ u{7}; @ w(8); (void)static_cast<@&>(u);\n  \
                 int (@::*mp)() const = &@::get;\n  ref(p);\n  D d; D o(1);\n  \
                 return tpl(u) + (u.*mp)() + s + l(t).get() - 17 + d.get() + o.get() - 9\n    \
                 + v.x.get() - 1 + e.get() - 1 + (n::pass(&w) != &w);\n}\n",
            ),
        ],
    );
}

#[test]
fn wp944_constructors_and_destructors() {
    renamed(
        "n::T",
        &[
            (
                "out-of-line",
                "namespace n { struct @ { @(); @(int); ~@(); template <class X> @(X, int); };\n\
                 @::@() {} n::@::@(int) {} @::~@() {} template <class X> @::@(X, int) {} }\n\
                 int main() { n::@ t(1, 2); }\n",
            ),
            // `T::T` names the constructor in the using-declaration, the class
            // in the elaborated type and before a member's name.
            (
                "injected",
                "namespace n { struct @ { @* p; int m; @(@* q = nullptr) : p(q), m(0) {}\n\
                 static void f2() {} void f() { @::f2(); } }; }\n\
                 struct D : n::@ { using @::@; @* a; D::@* b; int g() { return @::m; } };\n\
                 int main() { D d; struct n::@::@ e; return d.@::m + d.D::@::m + d.g() + e.m; }\n",
            ),
            (
                "inherited",
                "namespace n { struct @ { @(int a) : v(a) {} int v; }; }\n\
                 struct D : n::@ { using n::@::@; };\n\
                 namespace m { struct T : n::@ { using n::@::@; }; }\n\
                 int main() { D d(1); m::T e(2); return d.v + e.v - 3; }\n",
            ),
            // The renamed class is the one that inherits: its base stays.
            (
                "inherits",
                "namespace n { struct B { B(int a) : v(a) {} int v; };\n\
                 struct @ : B { using B::B; }; }\nint main() { n::@ d(1); return d.v - 1; }\n",
            ),
            (
                "inherited-by-alias",
                "namespace n { struct @ { @(int a) : v(a) {} int v; }; }\n\
                 namespace m { typedef n::@ T; }\n\
                 struct D : n::@ { typedef n::@ Base; using Base::Base; };\n\
                 struct E : n::@ { using Super = n::@; using Super::@; };\n\
                 struct F : n::@ { using m::T::T; };\n\
                 int main() { D d(1); E e(2); F f(3); return d.v + e.v + f.v - 6; }\n",
            ),
            (
                "destructor-calls",
                "namespace n { struct @ { ~@() {} }; typedef @ Al; }\ntypedef n::@ A; \
                 using n::Al;\nvoid f(void* b) { ((A*)b)->~A(); ((A*)b)->~@(); \
                 ((A*)b)->n::@::~@(); ((A*)b)->A::~A(); ((A*)b)->~Al(); }\n\
                 int main() { char b[1]; f(b); return 0; }\n",
            ),
            (
                "friends",
                "namespace m { struct T { T(); }; }\n\
                 namespace n { struct @ { @(); @(int); ~@(); int f(); };\n\
                 class C { friend @::@(); friend n::@::@(int); friend @:: ~ @();\n\
                 friend int @::f(); friend m::T::T(); int a = 0; };\n\
                 @::@() { C c; c.a = 1; } @::@(int) {} @::~@() { C c; c.a = 1; }\n\
                 int @::f() { C c; return c.a; } }\n\
                 m::T::T() { n::C c; c.a = 2; }\n\
                 int main() { m::T u; n::@ t; return t.f(); }\n",
            ),
            (
                "macro-argument",
                "#define CTOR(X) X() {}\n#define ID(x) x\n\
                 namespace n { struct @ { int a = 0; CTOR(@) }; }\n\
                 int main() { ID(n::@) t; return t.a; }\n",
            ),
        ],
    );
}

#[test]
fn wp944_uses_in_types_and_templates() {
    renamed(
        "n::T",
        &[
            (
                "dependent-base",
                "namespace n { struct @ { int v = 0; }; }\n\
                 template <class X> struct B : X { int k = 0; };\n\
                 template <class X> struct D : B<X> { int f() { return this->k; } };\n\
                 int main() { D<n::@> d; return d.f() + d.v; }\n",
            ),
            // The alias keeps its name.
            (
                "aliases",
                "namespace n { struct @ { int v = 0; }; typedef @ A; using C = @; using P = @*; }\n\
                 int main() { n::A a; n::C c; n::P p = &a; return a.v + c.v + p->v; }\n",
            ),
            (
                "specialisations",
                "namespace n { struct @ { int a = 0; }; }\n\
                 template <class X> struct V { static int k(); };\n\
                 template <> struct V<n::@> { n::@ y; static int k(); };\n\
                 int V<n::@>::k() { return 0; }\n\
                 template <class X> struct W { X x; int g() { return 0; } };\n\
                 extern template struct W<n::@>; template struct W<n::@>;\n\
                 template <class X> int fn(X) { return 1; }\n\
                 template <> int fn(n::@) { return 0; }\n\
                 template <class X = n::@> struct Y { X x; };\n\
                 int main() { W<n::@> w; Y<> y; return V<n::@>::k() + w.g() + fn(n::@()) + y.x.a; }\n",
            ),
            (
                "exceptions",
                "namespace n { struct @ { int a = 0; }; }\n\
                 void f() noexcept(sizeof(n::@) == 1) { throw n::@(); }\n\
                 int main() { try { f(); } catch (n::@*) {} catch (const n::@& t) { return t.a; }\n\
                 return 1; }\n",
            ),
            (
                "conversions",
                "namespace n { struct @ { int a = 0; }; }\n\
                 struct S { operator n::@() const { return {}; } operator n::@*(); };\n\
                 S::operator n::@*() { return 0; }\n\
                 int main() { S s; n::@ t = s; return t.a + s.operator n::@().a; }\n",
            ),
            (
                "expressions",
                "namespace n { struct @ { int a; virtual ~@() {} @(int x = 0) : a(x) {} }; }\n\
                 struct E : n::@ {}; template <class X> using Al = n::@;\n\
                 auto tr(n::@* p = new n::@(0)) -> n::@* { return p; }\n\
                 alignas(n::@) char buf[64]; template <class X> struct P;\n\
                 template <class R> struct P<R (*)(n::@)> { static constexpr int k = 0; };\n\
                 int main() { Al<int> al; E e; n::@* pe = &e; int n::@::*m = &n::@::a;\n\
                 n::@ (*fp)(n::@) = nullptr; auto g = [](auto, n::@) { return 0; };\n\
                 return (dynamic_cast<E*>(pe) == nullptr) + decltype(n::@())().a + al.a + e.*m\n\
                 + P<void (*)(n::@)>::k + g(1, *pe) + (reinterpret_cast<n::@*>(0) != nullptr)\n\
                 + ((n::@ const&)e).a + n::@{}.a + (fp != nullptr) + tr()->a; }\n",
            ),
            (
                "qualifier",
                "namespace n { struct @ { struct I { int a = 0; I(); }; enum E { x }; typedef int W;\n\
                 static int s; template <class X> struct M { X x; };\n\
                 template <class X> static X id(X x) { return x; } };\n\
                 @::I::I() {} int @::s = 0; }\n\
                 int main() { n::@::I i; n::@::W w = n::@::x; n::@::M<int> m{0};\n\
                 return i.a + w + n::@::s + m.x + n::@::id<int>(0); }\n",
            ),
            (
                "used-by-name",
                "namespace n { struct @ { int a = 0; }; }\n\
                 namespace m { using n::@; @ t; } using namespace m;\n\
                 int main() { @ x; return x.a + m::@().a + m::t.a; }\n",
            ),
        ],
    );
}

#[test]
fn wp944_where_the_class_is_declared() {
    renamed(
        "n::T",
        &[
            (
                "union",
                "namespace n { union @ { int a; float b; @() : a(0) {} ~@() {} }; }\n\
                 int main() { n::@ t; return t.a; }\n",
            ),
            (
                "class",
                "namespace n { class @; class @ { public: int a = 0; }; }\n\
                 int main() { class n::@ t; return t.a; }\n",
            ),
            (
                "elaborated",
                "namespace n { struct @; struct @* g(struct @*); struct @ { int a = 0; };\n\
                 struct @* g(struct @* t) { return t; } }\n\
                 int main() { n::@ t; return n::g(&t)->a; }\n",
            ),
            (
                "first-by-a-friend",
                "namespace n { class C { friend struct @; int a = 0; };\n\
                 struct @ { int g(C& c) { return c.a; } }; }\n\
                 int main() { n::C c; n::@ t; return t.g(c); }\n",
            ),
        ],
    );
    renamed(
        "n::O::T",
        &[
            (
                "member",
                "namespace n { struct O { struct @ { int a = 0; @(); }; @ t; }; O::@::@() {} }\n\
                 int main() { n::O::@ t; n::O o; return o.t.a + t.a; }\n",
            ),
            // The member of `O<char>`, which the program specialises, is
            // another class.
            (
                "member-of-template",
                "namespace n { template <class X> struct O { struct @ { @(); ~@(); int a; }; };\n\
                 template <class X> O<X>::@::@() : a(0) {} template <class X> O<X>::@::~@() {}\n\
                 template <> O<int>::@::@() : a(3) {} template struct O<long>;\n\
                 template <> struct O<char> { struct T { int a = 1; }; }; }\n\
                 int main() { n::O<int>::@ t; n::O<long>::@ u; n::O<char>::T c;\n\
                 return t.a - 3 + u.a + c.a - 1; }\n",
            ),
        ],
    );
}

/// What spells the name and is another entity, or no name at all, is left.
#[test]
fn wp944_what_is_no_name_of_the_class_stays() {
    renamed(
        "n::T",
        &[
            (
                "other-namespace",
                "namespace n { struct @ { int a = 0; }; }\n\
                 namespace m { struct T { T() {} ~T() {} int b = 0; }; }\n\
                 int main() { n::@ t; m::T u; return t.a + u.b; }\n",
            ),
            (
                "local-class",
                "namespace n { struct @ { int a = 0; };\n\
                 int f() { struct T; T* p = 0; struct T { int b; T() : b(0) {} ~T() {} };\n\
                 T t; return t.b + (p != 0); } }\nint main() { n::@ t; return t.a + n::f(); }\n",
            ),
            // A member of the class may have the new name already.
            (
                "member-of-the-new-name",
                "namespace n { struct @ { int U = 0; }; }\nint main() { n::@ t; return t.U; }\n",
            ),
        ],
    );
    let out = renamed_files(
        "mentions",
        "n::T",
        CLASS,
        &[(
            "src/a.cpp",
            "#define NAME \"T\"\n#define T2 1\n// T in a comment\n\
             namespace n { struct @ { int v = 0; }; const char* s = \"n::T\"; }\n\
             int main() { n::@ a; return a.v + (NAME[0] != 84); }\n",
        )],
    );
    // The two strings and the comment are reported, not changed.
    assert!(out.stdout.contains("mentions 3"), "{out:?}");
    assert_eq!(out.stdout.matches("residue mention: ").count(), 3, "{out:?}");
}

/// A reference in a macro's body is edited there (WP-1103), of a class and of
/// a function.
#[test]
fn wp944_a_reference_in_a_macro_body() {
    renamed(
        "n::T",
        &[(
            "macro-body",
            "namespace n { struct @ { int v = 0; }; }\n#define MK n::@ a\n\
             int main() { MK; return a.v; }\n",
        )],
    );
    let text = "namespace n { int @() { return 0; } }\n#define MK n::@()\n\
                int main() { return MK; }\n";
    let more = ["--kind", "function"];
    renamed_files("macro-body-function", "n::T", &more, &[("src/a.cpp", text)]);
}

#[test]
fn wp944_refused_before_the_verification() {
    const R: &str = "state refused";
    let refused = |name, more, text, lines: &[&str]| not_written(name, "n::T", more, text, lines);
    // As for a function: the words are the function rename's.
    refused(
        "macro-body-constructor",
        CLASS,
        "namespace n { struct @;\n#define CTOR @() {}\nstruct @ { int a = 0; CTOR }; }\n\
         int main() { n::@ t; return t.a; }\n",
        &[R, "refusal site_refused macro_body: "],
    );
    refused(
        "taken",
        CLASS,
        "namespace n { struct @ { int v = 0; }; int U(); }\nint main() { return n::@().v; }\n",
        &[R, "refusal name_taken: n::T "],
    );
    refused(
        "class-template",
        CLASS,
        "namespace n { template <class X> struct @ { X v = 0; }; }\n\
         int main() { return n::@<int>().v; }\n",
        &[R, "refusal subject_unsupported: n::T "],
    );
    refused(
        "enumeration",
        CLASS,
        "namespace n { enum class @ { a }; }\nint main() { return (int)n::@::a; }\n",
        &[R, "refusal subject_unsupported: n::T "],
    );
    // The alias of the class's own name is no class.
    refused(
        "typedef-of-its-own-name",
        CLASS,
        "namespace n { typedef struct @ { int v; } @; }\nint main() { return n::@().v; }\n",
        &[R, "refusal subject_unsupported: n::T "],
    );
    // `compl` for `~`: the declaration's row does not give the name.
    refused(
        "compl",
        CLASS,
        "namespace n { struct @ { int a = 0; compl @() {} }; }\nint main() { return n::@().a; }\n",
        &[R, "refusal subject_unreachable: n::T "],
    );
}

/// What only the parse of the result shows.
#[test]
fn wp944_refused_by_the_verification() {
    const N: &str = "state not_verified";
    // A local of the new name takes the class's place.
    not_written(
        "local",
        "n::T",
        CLASS,
        "namespace n { struct @ { int v = 0; }; }\n\
         using n::@; int main() { int U = 0; @ a; return a.v + U; }\n",
        &[N],
    );
    // The result compiles, and `sizeof` is another entity's: 9 becomes 1.
    not_written(
        "local-sizeof",
        "n::T",
        CLASS,
        "namespace n { struct @ { char c; }; }\n\
         using n::@; int main() { char U[9]; U[0] = 0; return sizeof(@) - 1 + U[0]; }\n",
        &[N],
    );
    // The injected name `n::U` hides `::U` in a derived class.
    not_written(
        "injected-name-captures",
        "n::T",
        CLASS,
        "namespace n { struct @ { char c; }; } struct U { char c[9]; };\n\
         struct D : n::@ { int f() { return sizeof(U); } };\nint main() { return D().f() - 9; }\n",
        &[N],
    );
    // A dependent name of a type is renamed, and its comparison is not
    // built (`spec/landed/edits/WP-154.md`): nothing is published.
    not_written(
        "dependent-type-name",
        "n::O::T",
        CLASS,
        "namespace n { struct O { struct @ { int v = 0; }; }; }\n\
         template <class X> int k() { typename X::@ t; return t.v; }\n\
         int main() { return k<n::O>(); }\n",
        &[N],
    );
    // In a template that is never instantiated nothing says what it names.
    not_written(
        "not-instantiated",
        "n::O::T",
        CLASS,
        "namespace n { struct O { struct @ { int v = 0; }; }; }\n\
         template <class X> int k() { typename X::@ t; return t.v; }\n\
         int main() { return n::O::@().v; }\n",
        &["state verified_with_residue", "place "],
    );
}

/// The kinds: without `--kind` a class is renamed, with an older one it is
/// refused as before.
#[test]
fn wp944_the_kinds() {
    const BOTH: &str = "namespace n { struct @ { int a = 0; }; int @(int x) { return x; } }\n\
         int main() { struct n::@ t; return t.a + n::@(0); }\n";
    renamed_files("no-kind", "n::T", &[], &[("src/a.cpp", BOTH)]);
    let one = "namespace n { struct @ { int a = 0; }; }\nint main() { return n::@().a; }\n";
    for kind in ["function", "variable"] {
        let lines = ["state refused", "refusal subject_unsupported: n::T "];
        not_written(kind, "n::T", &["--kind", kind], one, &lines);
    }
    not_written("both", "n::T", CLASS, BOTH, &["refusal subject_unsupported: n::T(int) "]);
}
