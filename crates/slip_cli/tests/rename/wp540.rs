//! WP-540, digest §§2.4 and 4.3. Rename an unrelated function and require strict verification
//! of the complete observer, including its unedited bodies.
use super::{Tree, last_state};

fn strict(name: &str, body: &str) {
    let tree = Tree::new(&format!("wp540-{name}"));
    let src = format!(
        "namespace llvm {{ inline unsigned PowerOf2Ceil(unsigned x) {{ return x; }} }}\n{body}\n"
    );
    tree.write("src/a.cpp", &src);
    // Only the compiler resource headers are needed, including on hosts
    // without the C library headers that a hosted xmmintrin.h includes.
    tree.db(&["src/a.cpp"]);
    tree.write("cdb.json", &tree.read("cdb.json").replace(" -c ", " -ffreestanding -c "));
    let out = tree.slip(&[
        "rename",
        "--db",
        "cdb.json",
        "--from",
        "llvm::PowerOf2Ceil",
        "--to",
        "powerOf2Ceil",
        "--owned",
        "src",
        "--store",
        "store",
        "-j",
        "1",
        "--write",
    ]);
    assert_eq!(out.code(), Some(0), "{name}: {out:?}");
    assert_eq!(last_state(&out), Some("verified"), "{name}: {out:?}");
    assert!(out.has_line("tier strict: strict 1, by_outcome 0, not_accepted 0"), "{out:?}");
    assert!(out.has_line("verify: verified 1, unchanged 0, mismatch 0,"), "{out:?}");
    assert_eq!(tree.read("src/a.cpp"), src.replace("PowerOf2Ceil", "powerOf2Ceil"));
}

#[test]
fn wp540_block_vector_typedef_and_alias_are_strict() {
    for (name, decl, use_site) in [
        ("minimal", "typedef float v2f __attribute__((__vector_size__(8)));", "v2f b; (void)b;"),
        ("alias", "using v2f = float __attribute__((__vector_size__(8)));", "v2f b;"),
        ("chain", "typedef float v2f __attribute__((vector_size(8)));", "typedef v2f w2f; w2f b;"),
        ("pointer", "typedef float v2f __attribute__((vector_size(8)));", "v2f *b;"),
        ("ext", "typedef float v2f __attribute__((ext_vector_type(2)));", "v2f b;"),
    ] {
        strict(name, &format!("void f() {{ {decl} {use_site} }}"));
    }
}

#[test]
fn wp540_independent_fold_and_aligned_typedef_are_strict() {
    strict("vector", "void f(){typedef int I; I i; float v __attribute__((vector_size(8)));}");
    strict("width", "void f(){typedef int I; I i; _BitInt(8) v = 0;}");
    strict("aligned", "void f(){typedef int I __attribute__((aligned(8))); I a;}");
}

#[test]
fn wp540_packed_aliasing_load_is_strict() {
    strict(
        "packed",
        "static inline float load2(const void *p) {
        typedef float v2f __attribute__((__vector_size__(8)));
        struct S { v2f u; } __attribute__((__packed__, __may_alias__));
        v2f b = ((const S *)p)->u;
        return b[0];
    }
    unsigned use(unsigned n) { return llvm::PowerOf2Ceil(n); }",
    );
}

#[cfg(target_arch = "x86_64")]
#[test]
fn wp540_xmmintrin_loads_and_stores_are_strict() {
    strict("xmmintrin", "#include <xmmintrin.h>");
}

#[test]
fn wp540_nested_and_instantiated_local_aliases_are_strict() {
    strict(
        "nested",
        "void f() {
        []{ typedef int A; A x; float v __attribute__((vector_size(8))); }();
        struct C { void m(){ using B = int; B n; _BitInt(8) v; } }; C{}.m();
    }
    template<class T> void g(){ typedef T I; I x; float v __attribute__((vector_size(8))); }
    void run(){ g<int>(); }",
    );
}

#[test]
fn wp540_other_block_entities_under_a_fold_are_strict() {
    strict(
        "neighbors",
        "namespace lib { int i; using T = int; }
    void f(int p) {
        using lib::i; using lib::T;
        T v[2]={1,2}; auto [x,y]=v; enum E { X };
        float folded __attribute__((vector_size(8)));
        goto lab; lab: i = x + y + p + X;
    }",
    );
}

#[test]
fn wp540_redeclared_block_typedef_under_fold_is_strict() {
    strict(
        "redecl-vector",
        "void f(){ typedef int I; typedef int I; I x = 0; (void)x; \
         float v __attribute__((vector_size(8))); (void)v; }",
    );
    strict(
        "redecl-width",
        "void f(){ typedef int I; typedef int I; I x = 0; (void)x; _BitInt(8) v = 0; (void)v; }",
    );
}

// Known limit: an aligned block-scope typedef belongs to `f`'s unit, not to
// the derived specialisation of a generic lambda nested inside `f`. Until an
// outer alias form exists, naming `I` inside the derived unit stays fail-closed
// (`key/local` on the derived unit) rather than silently waiving it.
#[test]
fn wp540_aligned_alias_in_generic_lambda_specialisation_known_limit() {
    let tree = Tree::new("wp540-aligned-generic-limit");
    let body = "void f(){ typedef int I __attribute__((aligned(8))); \
                auto l = [](auto y){ I a = y; return a; }; l(1); }";
    let src = format!(
        "namespace llvm {{ inline unsigned PowerOf2Ceil(unsigned x) {{ return x; }} }}\n{body}\n"
    );
    tree.write("src/a.cpp", &src);
    tree.db(&["src/a.cpp"]);
    tree.write("cdb.json", &tree.read("cdb.json").replace(" -c ", " -ffreestanding -c "));
    let out = tree.slip(&[
        "rename",
        "--db",
        "cdb.json",
        "--from",
        "llvm::PowerOf2Ceil",
        "--to",
        "powerOf2Ceil",
        "--owned",
        "src",
        "--store",
        "store",
        "-j",
        "1",
        "--write",
    ]);
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert_eq!(last_state(&out), Some("not_verified"), "{out:?}");
    assert!(
        out.has_line(
            "tier not_accepted: strict 0, by_outcome 0, not_accepted 1; run reasons no_observer"
        ),
        "{out:?}"
    );
    assert!(
        out.stdout.contains(
            "finding derived_indeterminate f()::local(0)::operator()<int>(int) const::<definition>:"
        ),
        "{out:?}"
    );
    assert_eq!(tree.read("src/a.cpp"), src);
}
