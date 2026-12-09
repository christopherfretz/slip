//! Design 231r's fixtures (`docs/design/notes/231r-cxx/`), shared by the
//! digest tests (`slip_digest/tests/head_coverage.rs`) and the Nope twins
//! (`slip_kiln/tests/nope_twins.rs`). Each body follows
//! `#include "head.h"`; image A is as written, image B is `-DB`
//! (`n::S::X` renamed to `h`, so `T::X` finds `Base::X`). Each case names
//! its clang 19 proof, relative to `docs/design/notes/231r-cxx/`: with
//! `void_t` spelled `VT`, `-DPROOF -DB` fires a `static_assert` on
//! `Base::X` (the image compiles and its meaning changed). `fr1/` holds
//! the proofs of the fix round's own variants (`fr1/results.txt`).
//!
//! The Nope twin of a case is its body with `::X` replaced by `::Nope`, a
//! member nothing declares. `nope` is clang 19's verdict on it and, where
//! Kiln diverges today, the Kiln request that closes the divergence
//! (design 231r §2.1: a divergence means Kiln never performed the
//! substitution, so no row and no miss can exist for it).

#![allow(dead_code, reason = "each test binary uses a part")]

/// `docs/design/notes/231r-cxx/head.h`, byte for byte.
pub const HEAD: &str = include_str!("../../../../docs/design/notes/231r-cxx/head.h");

/// clang 19's verdict on a case's Nope twin, and Kiln's where it differs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nope {
    /// clang rejects; Kiln rejects.
    Rejects,
    /// clang accepts (SFINAE falls to another candidate or the primary);
    /// Kiln accepts.
    Accepts,
    /// clang rejects; Kiln accepts today (it never substitutes): the
    /// request that closes it.
    KilnAccepts(&'static str),
    /// clang accepts; Kiln rejects today: the request that closes it.
    KilnRejects(&'static str),
}

/// One fixture.
#[derive(Clone, Copy, Debug)]
pub struct Case<'a> {
    pub name: &'a str,
    /// The clang 19 proof, relative to `docs/design/notes/231r-cxx/`.
    pub proof: &'a str,
    pub body: &'a str,
    pub std: &'a str,
    /// Other files: `(path, text)`.
    pub files: &'a [(&'a str, &'a str)],
    /// The files of `files` that are a dependency's (read-only).
    pub read_only: &'a [&'a str],
    pub nope: Nope,
}

impl<'a> Case<'a> {
    pub const fn new(name: &'a str, proof: &'a str, nope: Nope, body: &'a str) -> Self {
        Self { name, proof, body, std: "c++20", files: &[], read_only: &[], nope }
    }
}

use Nope::{Accepts, Rejects};

const MX_CD: &str = "#define MX(a) a\ntemplate <class T> struct CD { MX(void_t<typename T::X>) *a; MX(void_t<typename T::X>) *b; };\n";

/// §10 item 1 (miss conservation, class C3): a miss keyed to an undecided
/// synthesized unit (`bg_gic2`, V2), to a class (`r3a`, MF1), to a decided
/// unit (`pm3`), with a row beside it (`bg_implicit_default`); and the
/// round's own variants: a miss keyed to a declaration of another file,
/// owned and read-only, and to a function whose unit decides it. Since
/// Kiln WP-4850 the implicit guide's default template argument of
/// `bg_gic2` and `bg_implicit_default` has its row; their miss roles moved
/// to [`HOLE_MISSES`]' `bg_hole_param` and `bg_hole_param_default`.
pub const MISSES: &[Case<'static>] = &[
    Case::new(
        "bg_gic2",
        "bg_gic2.cpp",
        Rejects,
        "template <class T> struct D { template <class U, class = void_t<typename U::X>> D(T, U) {} D(int, n::S) {} };\nD d{1, n::S{}};\n",
    ),
    Case::new(
        "r3a_macro_explicit",
        "r3a_macro_explicit.cpp",
        Rejects,
        "#define MX(a) a\ntemplate <class T> struct G { explicit(sizeof(MX(void_t<typename T::X> *)) > 0) G(T) {} };\nG g{n::S{}};\n",
    ),
    Case::new(
        "pm3",
        "probe/pm3.cpp",
        Rejects,
        "#define MX(a) a\ntemplate <class T> struct CD { MX(typename T::X) a; MX(typename T::X) *b; };\nCD<n::S> x;\n",
    ),
    Case::new(
        "bg_implicit_default",
        "bg_implicit_default.cpp",
        Rejects,
        "template <class T> struct D { template <class U, class = void_t<typename U::X>> D(T, U) {} };\nD d{1, n::S{}};\n",
    ),
    Case {
        files: &[("lib.h", MX_CD)],
        ..Case::new(
            "miss_other_file",
            "fr1/miss_other_file.cpp",
            Rejects,
            "#include \"lib.h\"\nCD<n::S> x;\n",
        )
    },
    Case {
        files: &[("lib.h", MX_CD)],
        read_only: &["lib.h"],
        ..Case::new(
            "miss_read_only_file",
            "fr1/miss_other_file.cpp",
            Rejects,
            "#include \"lib.h\"\nCD<n::S> x;\n",
        )
    },
    Case::new(
        "miss_fn_body",
        "fr1/miss_fn_body.cpp",
        Rejects,
        "#define MX(a) a\ntemplate <class T> int f() { MX(void_t<typename T::X>) *a = nullptr; MX(void_t<typename T::X>) *b = a; return b ? 1 : 0; }\nint u = f<n::S>();\n",
    ),
];

/// The declarator Kiln WP-4477 still fails closed on (Kiln's
/// `wp4477_declarator_shape_matrix` cell `fail_closed_hole_after_outer_event`):
/// the array bound of a nested parameter is registered after the outer
/// return type has claimed the tokens around it, so a `T::X` gets a miss.
const HOLE_CD: &str = concat!(
    "template <class T> struct CD { ",
    "void (*(*cb)(int (*q[sizeof(typename T::X)])(int)))(typename T::X)",
    "; };\n"
);

/// [`MISSES`]' miss-path variants at a shape Kiln still misses. Since
/// Kiln WP-4477 each macro-spelled `T::X` of [`MISSES`] has its own row,
/// so their misses are gone. A miss keyed to a decided unit (`pm3`'s
/// role), to a declaration of another file, owned and read-only, and to a
/// function whose unit decides it. Proofs: `wp347/`. Since Kiln WP-4850
/// rows `bg_gic2`'s default, the same declarator as a constructor
/// template's parameter is the miss keyed to an undecided implicit guide
/// (`bg_hole_param`, V2's role), alone and beside the default's row
/// (`bg_hole_param_default`, `bg_implicit_default`'s role). Proofs:
/// `wp367/`.
pub const HOLE_MISSES: &[Case<'static>] = &[
    Case::new(
        "bg_hole_param",
        "wp367/bg_hole_param.cpp",
        Rejects,
        concat!(
            "template <class T> struct D { template <class U> D(T, U, ",
            "void (*(*)(int (*[sizeof(VT(typename U::X) *)])(int)))(typename U::X)",
            " = nullptr) {} D(int, n::S) {} };\nD d{1, n::S{}};\n"
        ),
    ),
    Case::new(
        "bg_hole_param_default",
        "wp367/bg_hole_param_default.cpp",
        Rejects,
        concat!(
            "template <class T> struct D { template <class U, class = VT(typename U::X)> D(T, U, ",
            "void (*(*)(int (*[sizeof(VT(typename U::X) *)])(int)))(typename U::X)",
            " = nullptr) {} D(int, n::S) {} };\nD d{1, n::S{}};\n"
        ),
    ),
    Case::new(
        "hole_member",
        "wp347/hole_member.cpp",
        Rejects,
        concat!(
            "template <class T> struct CD { ",
            "void (*(*cb)(int (*q[sizeof(typename T::X)])(int)))(typename T::X)",
            "; };\nCD<n::S> x;\n"
        ),
    ),
    Case {
        files: &[("lib.h", HOLE_CD)],
        ..Case::new(
            "hole_other_file",
            "wp347/hole_other_file.cpp",
            Rejects,
            "#include \"lib.h\"\nCD<n::S> x;\n",
        )
    },
    Case {
        files: &[("lib.h", HOLE_CD)],
        read_only: &["lib.h"],
        ..Case::new(
            "hole_read_only_file",
            "wp347/hole_other_file.cpp",
            Rejects,
            "#include \"lib.h\"\nCD<n::S> x;\n",
        )
    },
    Case::new(
        "hole_fn_body",
        "wp347/hole_fn_body.cpp",
        Rejects,
        concat!(
            "template <class T> int f() { ",
            "void (*(*cb)(int (*q[sizeof(typename T::X)])(int)))(typename T::X)",
            " = nullptr; return cb ? 1 : 0; }\nint u = f<n::S>();\n"
        ),
    ),
];

/// §10 item 3 (classes C1/C2): class template argument deduction
/// through an alias template. Since Kiln WP-4189 (pin `d3d1d6964`,
/// WP-270) Kiln substitutes the deducibility check (each twin is rejected,
/// as clang rejects it) and records a row for each: a Mismatch by that
/// row. WP-231's `<order>` guard G1 covered them until its merge round.
pub const ALIAS_CTAD: &[Case<'static>] = &[
    Case::new(
        "bg_alias_default",
        "bg_alias_default.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\nGA3 ga{n::S{}};\n",
    ),
    Case::new(
        "bg_ag1_requires",
        "bg_ag1_requires.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T> requires (sizeof(void_t<typename T::X> *) > 0) using GA3 = G3<T>;\nGA3 ga{n::S{}};\n",
    ),
    Case::new(
        "bg_ag2_nttp_default",
        "bg_ag2_nttp_default.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, int N = sizeof(void_t<typename T::X> *)> using GA3 = G3<T>;\nGA3 ga{n::S{}};\n",
    ),
    Case::new(
        "bg_ag4_alias_of_alias",
        "bg_ag4_alias_of_alias.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\ntemplate <class T> using GA4 = GA3<T>;\nGA4 ga{n::S{}};\n",
    ),
    Case::new(
        "bg_ag6_rhs",
        "bg_ag6_rhs.cpp",
        Rejects,
        "template <class P1, class P2> struct G4 { G4(P2) {} };\ntemplate <class T> using GA4 = G4<void_t<typename T::X>, T>;\nGA4 g{n::S{}};\n",
    ),
    Case::new(
        "bg_alias_concrete_guide",
        "bg_alias_concrete_guide.cpp",
        Rejects,
        "template <class T, class U> struct G5 { G5(T, U, void *) {} };\ntemplate <class T, class U> G5(T, U, void_t<typename T::X> *) -> G5<T, U>;\ntemplate <class U> using GA5 = G5<n::S, U>;\nGA5 g{n::S{}, 1, nullptr};\n",
    ),
    Case::new(
        "row78_alias_explicit",
        "probe/ex3.cpp",
        Rejects,
        "template <class T, class U> struct G5 { G5(T, U) {} };\ntemplate <class T, class U> explicit(sizeof(typename T::X) > 0) G5(T, U) -> G5<T, U>;\ntemplate <class U> using GA5 = G5<n::S, U>;\nGA5 g{n::S{}, 1};\n",
    ),
];

/// §10 item 3's site variants (the round's own, `fr1/`): alias CTAD at
/// each placeholder site, each a Mismatch by Kiln WP-4189's row (pin
/// `d3d1d6964`; their twins are rejected). `g1_uninstantiated` is the
/// one site with no synthesized guide (the pattern deduces nothing): it
/// verifies, correctly, since G1's removal. The `g1_macro_*` sites
/// (re-check c MF1) make the placeholder in a macro.
pub const ALIAS_CTAD_SITES: &[Case<'static>] = &[
    Case::new(
        "g1_new",
        "fr1/g1_new.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\nG3<n::S> *p = new GA3{n::S{}};\n",
    ),
    Case::new(
        "g1_functional_cast",
        "fr1/g1_functional_cast.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\nauto c = GA3(n::S{});\n",
    ),
    Case::new(
        "g1_return",
        "fr1/g1_return.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\nauto r() { return GA3{n::S{}}; }\nauto u = r();\n",
    ),
    Case::new(
        "g1_nttp",
        "fr1/g1_nttp.cpp",
        Rejects,
        "template <class T> struct G3 { constexpr G3(T) {} T t; };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\ntemplate <GA3 V> struct W {};\nW<G3<n::S>{n::S{}}> w;\n",
    ),
    Case::new(
        "g1_local",
        "fr1/g1_local.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\nvoid f() { GA3 g{n::S{}}; }\n",
    ),
    Case::new(
        "g1_namespace",
        "fr1/g1_namespace.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\nnamespace q { GA3 ga{n::S{}}; }\n",
    ),
    Case::new(
        "g1_static_member",
        "fr1/g1_static_member.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\nstruct M { static inline GA3 g{n::S{}}; };\n",
    ),
    Case::new(
        "g1_fn_template",
        "fr1/g1_fn_template.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\ntemplate <class U> void f(U u) { GA3 g{u}; }\ntemplate void f(n::S);\n",
    ),
    Case::new(
        "g1_ttp",
        "fr1/g1_ttp.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\ntemplate <template <class...> class TT> void f() { TT g{n::S{}}; }\ntemplate void f<GA3>();\n",
    ),
    Case::new(
        "g1_member_alias",
        "fr1/g1_member_alias.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class Q> struct H { template <class T, class = void_t<typename T::X>> using GA3 = G3<T>; };\nH<int>::GA3 ga{n::S{}};\n",
    ),
    Case::new(
        "g1_user_guide",
        "fr1/g1_user_guide.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\nG3(n::S) -> G3<n::S>;\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\nGA3 ga{n::S{}};\n",
    ),
    Case {
        std: "c++17",
        ..Case::new(
            "g1_cxx17_extension",
            "fr1/g1_cxx17_extension.cpp",
            Rejects,
            "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\nGA3 g{n::S{}};\n",
        )
    },
    // WP-231 re-check c MF1: the placeholder made by a macro, the whole
    // declaration (a16) or the alias's name (a17). They kill mutant MW
    // (G1 only on a placeholder written outside a macro).
    Case::new(
        "g1_macro_whole",
        "fr1/g1_macro_whole.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\n#define MK(A) A g{n::S{}};\nMK(GA3)\n",
    ),
    Case::new(
        "g1_macro_name",
        "fr1/g1_macro_name.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\n#define GA GA3\nGA g{n::S{}};\n",
    ),
    Case::new(
        "g1_uninstantiated",
        "fr1/g1_uninstantiated.cpp",
        Accepts,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\ntemplate <class U> void f(U u) { GA3 g{u}; }\n",
    ),
];

/// The G1 class's variants (WP-231 merge round, Kiln `d3d1d6964`): alias
/// CTAD through a written alias template, re-check c's a01-a21 (a16 and
/// a17 are `g1_macro_whole` and `g1_macro_name` above; a05 and a22 have
/// no image: clang 19 rejects both images) and the round's own: an alias
/// of an alias, member alias templates, a requires-clause, and a
/// deduction guide on the alias's target on both sides or added or
/// removed on side B only (`#ifdef B`). Each image compiles on clang 19
/// and `-DPROOF -DB` fires (`fr1/results.txt`); since G1's removal each
/// is a Mismatch by Kiln WP-4189's row. `a11_requires_expr`'s twin is
/// accepted (the requires-expression is false, not ill-formed).
pub const ALIAS_CTAD_VARIANTS: &[Case<'static>] = &[
    Case::new(
        "a01_alias3",
        "fr1/a01_alias3.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\ntemplate <class T> using GA4 = GA3<T>;\ntemplate <class T> using GA5 = GA4<T>;\nGA5 g{n::S{}};\n",
    ),
    Case::new(
        "a02_using_decl_ns",
        "fr1/a02_using_decl_ns.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\nnamespace q { template <class T, class = void_t<typename T::X>> using GA3 = G3<T>; }\nnamespace m { using q::GA3; }\nm::GA3 g{n::S{}};\n",
    ),
    Case::new(
        "a03_using_decl_block",
        "fr1/a03_using_decl_block.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\nnamespace q { template <class T, class = void_t<typename T::X>> using GA3 = G3<T>; }\nvoid f() { using q::GA3; GA3 g{n::S{}}; (void)g; }\n",
    ),
    Case::new(
        "a04_ns_alias",
        "fr1/a04_ns_alias.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\nnamespace q { template <class T, class = void_t<typename T::X>> using GA3 = G3<T>; }\nnamespace qa = q;\nqa::GA3 g{n::S{}};\n",
    ),
    Case::new(
        "a06_member_in_pattern",
        "fr1/a06_member_in_pattern.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class Q> struct H { template <class T, class = void_t<typename T::X>> using GA3 = G3<T>; static void m() { GA3 g{n::S{}}; (void)g; } };\nvoid k() { H<int>::m(); }\n",
    ),
    Case::new(
        "a07_derived_member",
        "fr1/a07_derived_member.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\nstruct H { template <class T, class = void_t<typename T::X>> using GA3 = G3<T>; };\nstruct DH : H {};\nDH::GA3 g{n::S{}};\n",
    ),
    Case::new(
        "a08_ttp_default",
        "fr1/a08_ttp_default.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\ntemplate <template <class...> class TT = GA3> void f() { TT g{n::S{}}; (void)g; }\ntemplate void f<>();\n",
    ),
    Case::new(
        "a09_ttp_pack",
        "fr1/a09_ttp_pack.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\ntemplate <template <class...> class... TT> void f() { ((void)TT{n::S{}}, ...); }\ntemplate void f<GA3>();\n",
    ),
    Case::new(
        "a11_requires_expr",
        "fr1/a11_requires_expr.cpp",
        Accepts,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\ntemplate <class U> concept CK = requires (U u) { GA3{u}; };\nbool b = CK<n::S>;\n",
    ),
    Case::new(
        "a12_decltype",
        "fr1/a12_decltype.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\nusing DT = decltype(GA3{n::S{}});\nDT *p = nullptr;\n",
    ),
    Case::new(
        "a13_sizeof",
        "fr1/a13_sizeof.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\nint s = sizeof(GA3{n::S{}});\n",
    ),
    Case::new(
        "a14_lambda_in_tmpl",
        "fr1/a14_lambda_in_tmpl.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\ntemplate <class U> void f(U u) { [&] { GA3 g{u}; (void)g; }(); }\ntemplate void f(n::S);\n",
    ),
    Case::new(
        "a15_generic_lambda",
        "fr1/a15_generic_lambda.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\ninline auto l = [](auto u) { GA3 g{u}; (void)g; return 0; };\nint k = l(n::S{});\n",
    ),
    Case::new(
        "a18_static_assert",
        "fr1/a18_static_assert.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\nstatic_assert(sizeof(GA3(n::S{})) > 0);\n",
    ),
    Case::new(
        "a19_tparam_default",
        "fr1/a19_tparam_default.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\ntemplate <class V = decltype(GA3{n::S{}})> struct WD {};\nWD<> wd;\n",
    ),
    Case::new(
        "a20_ttp_class_member",
        "fr1/a20_ttp_class_member.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\ntemplate <template <class...> class TT> struct W { static void m() { TT g{n::S{}}; (void)g; } };\nvoid k() { W<GA3>::m(); }\n",
    ),
    Case::new(
        "a21_alias_of_alias_ttp",
        "fr1/a21_alias_of_alias_ttp.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\ntemplate <template <class...> class TT> struct W { template <class T> using A = TT<T>; static void m() { A g{n::S{}}; (void)g; } };\nvoid k() { W<GA3>::m(); }\n",
    ),
    Case::new(
        "v_alias_of_alias_both_default",
        "fr1/v_alias_of_alias_both_default.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\ntemplate <class T, class = void_t<typename T::X>> using GA4 = GA3<T>;\nGA4 g{n::S{}};\n",
    ),
    Case::new(
        "v_alias_of_alias_outer_default",
        "fr1/v_alias_of_alias_outer_default.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T> using GA3 = G3<T>;\ntemplate <class T, class = void_t<typename T::X>> using GA4 = GA3<T>;\nGA4 g{n::S{}};\n",
    ),
    Case::new(
        "v_guide_added_b",
        "fr1/v_guide_added_b.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\n#ifdef B\ntemplate <class T, class = void_t<typename T::X>> G3(T) -> G3<T>;\n#endif\nGA3 g{n::S{}};\n",
    ),
    Case::new(
        "v_guide_both",
        "fr1/v_guide_both.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\ntemplate <class T, class = void_t<typename T::X>> G3(T) -> G3<T>;\nGA3 g{n::S{}};\n",
    ),
    Case::new(
        "v_guide_concrete_added_b",
        "fr1/v_guide_concrete_added_b.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\n#ifdef B\nG3(n::S) -> G3<n::S>;\n#endif\nGA3 g{n::S{}};\n",
    ),
    Case::new(
        "v_guide_plain_added_b",
        "fr1/v_guide_plain_added_b.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\n#ifdef B\ntemplate <class T> G3(T) -> G3<T>;\n#endif\nGA3 g{n::S{}};\n",
    ),
    Case::new(
        "v_guide_plain_removed_b",
        "fr1/v_guide_plain_removed_b.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\n#ifndef B\ntemplate <class T> G3(T) -> G3<T>;\n#endif\nGA3 g{n::S{}};\n",
    ),
    Case::new(
        "v_guide_removed_b",
        "fr1/v_guide_removed_b.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\n#ifndef B\ntemplate <class T, class = void_t<typename T::X>> G3(T) -> G3<T>;\n#endif\nGA3 g{n::S{}};\n",
    ),
    Case::new(
        "v_member_alias_nested_tmpl",
        "fr1/v_member_alias_nested_tmpl.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class Q> struct H { template <class R> struct I { template <class T, class = void_t<typename T::X>> using GA3 = G3<T>; }; };\nH<int>::I<long>::GA3 g{n::S{}};\n",
    ),
    Case::new(
        "v_member_alias_plain_class",
        "fr1/v_member_alias_plain_class.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\nstruct H { template <class T, class = void_t<typename T::X>> using GA3 = G3<T>; };\nH::GA3 g{n::S{}};\n",
    ),
    Case::new(
        "v_requires_concept",
        "fr1/v_requires_concept.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T> concept HX = sizeof(void_t<typename T::X> *) > 0;\ntemplate <class T> requires HX<T> using GA3 = G3<T>;\nGA3 g{n::S{}};\n",
    ),
    Case::new(
        "v_requires_conj",
        "fr1/v_requires_conj.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T> requires (sizeof(T) > 0 && sizeof(void_t<typename T::X> *) > 0) using GA3 = G3<T>;\nGA3 g{n::S{}};\n",
    ),
    Case::new(
        "v_requires_member_alias",
        "fr1/v_requires_member_alias.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\nstruct H { template <class T> requires (sizeof(void_t<typename T::X> *) > 0) using GA3 = G3<T>; };\nH::GA3 g{n::S{}};\n",
    ),
];

/// §10 item 3's controls: decided by rows. `ag8`
/// (explicit arguments, no deduction) and the non-alias guide shapes.
/// `g1_cxx17_none`: C++17, an alias template with explicit arguments
/// and class CTAD: the predicate does not fire.
pub const ALIAS_CONTROLS: &[Case<'static>] = &[
    Case::new(
        "inst_alias_explicit_ag8",
        "inst_alias_explicit_ag8.cpp",
        Rejects,
        "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\nGA3<n::S> ga{n::S{}};\n",
    ),
    Case::new(
        "bg_member_guide_outer",
        "bg_member_guide_outer.cpp",
        Rejects,
        "template <class T> struct O {\n  template <class U> struct I { I(U, void *) {} };\n  template <class U> I(U, void_t<typename T::X> *) -> I<U>;\n};\nO<n::S>::I i{1, nullptr};\n",
    ),
    Case::new(
        "bg_nested_implicit_outer",
        "bg_nested_implicit_outer.cpp",
        Rejects,
        "template <class T> struct O2 {\n  template <class U> struct I { I(U, void_t<typename T::X> * = nullptr) {} };\n};\nO2<n::S>::I i{1};\n",
    ),
    Case::new(
        "ex1",
        "probe/ex1.cpp",
        Rejects,
        "template <class T> struct O { template <class U> struct I { explicit(sizeof(typename T::X) > 0) I(U) {} }; };\nO<n::S>::I i{1};\n",
    ),
    Case::new(
        "ex2",
        "probe/ex2.cpp",
        Rejects,
        "template <class T> struct O { template <class U> struct I { I(U) {} }; template <class U> explicit(sizeof(typename T::X) > 0) I(U) -> I<U>; };\nO<n::S>::I i{1};\n",
    ),
    Case::new(
        "ex4",
        "probe/ex4.cpp",
        Rejects,
        "template <class T> struct O { template <class U> struct I { template <class V, class = void_t<typename T::X, V>> I(U, V) {} }; };\nO<n::S>::I i{1, 2};\n",
    ),
    Case {
        std: "c++17",
        ..Case::new(
            "g1_cxx17_none",
            "fr1/g1_cxx17_none.cpp",
            Rejects,
            "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\nG3 g{n::S{}};\nGA3<n::S> h{n::S{}};\n",
        )
    },
];

/// §10 item 4 (K7, class C2): constructs Kiln did not substitute before
/// Kiln WP-4191 (instantiation-dependent, not dependent). Expected-wrong
/// pins to Kiln `89a60edbe`; from `d3d1d6964` (WP-270) Kiln substitutes
/// them, rejects each twin and records a row: Mismatch by row. The design's
/// six, then the positions of the `k7sweep.py` sweep where clang rejects
/// the twin and Kiln accepts it, as the C1 matrix met them
/// (`noexcept_operand`, `nttp_type_class_explicit`) or the sweep lists
/// them.
pub const K7: &[Case<'static>] = &[
    Case::new(
        "dc_nttp_default",
        "dc_nttp_default.cpp",
        Rejects,
        "template <class T, void_t<typename T::X> *P = nullptr> struct DN {};\nDN<n::S> x;\n",
    ),
    Case::new(
        "redecl_noexcept",
        "redecl_noexcept.cpp",
        Rejects,
        "template <class T> int rn(T) noexcept(sizeof(void_t<typename T::X> *) > 0);\ntemplate <class T> int rn(T) noexcept(sizeof(void_t<typename T::X> *) > 0) { return 0; }\nint u = rn(n::S{});\n",
    ),
    Case::new(
        "redecl_fn_head",
        "redecl_fn_head.cpp",
        Rejects,
        "template <class T, void_t<typename T::X> * = nullptr> int rf(T);\ntemplate <class T, void_t<typename T::X> *> int rf(T) { return 0; }\nint u = rf(n::S{});\n",
    ),
    Case::new(
        "nttp_type_alias",
        "k7/nttp_type_alias.cpp",
        Rejects,
        "template <class T, void_t<typename T::X> *P = nullptr> using A = T;\nA<n::S> a;\n",
    ),
    Case::new(
        "noexcept_member",
        "k7/noexcept_member.cpp",
        Rejects,
        "template <class T> struct W { int m() noexcept(sizeof(void_t<typename T::X> *) > 0) { return 0; } };\nint u = W<n::S>{}.m();\n",
    ),
    Case::new(
        "explicit_ctor_tmpl",
        "k7/explicit_ctor_tmpl.cpp",
        Rejects,
        "struct W { template <class T> explicit(sizeof(void_t<typename T::X> *) > 0) W(T) {} };\nW w{n::S{}};\n",
    ),
    Case::new(
        "noexcept_operand",
        "fr1/noexcept_operand.cpp",
        Rejects,
        "template <class T> struct O { void f() noexcept(sizeof(void_t<typename T::X> *) > 0) {} };\nbool b = noexcept(O<n::S>{}.f());\n",
    ),
    Case::new(
        "nttp_type_class_explicit",
        "fr1/nttp_type_class_explicit.cpp",
        Rejects,
        "template <class T, void_t<typename T::X> *P> struct C {};\nC<n::S, nullptr> c;\n",
    ),
    Case::new(
        "nttp_type_var",
        "fr1/nttp_type_var.cpp",
        Rejects,
        "template <class T, void_t<typename T::X> *P = nullptr> int v = 0;\nint u = v<n::S>;\n",
    ),
    Case::new(
        "nttp_type_member_tmpl",
        "fr1/nttp_type_member_tmpl.cpp",
        Rejects,
        "struct H { template <class T, void_t<typename T::X> *P = nullptr> int g(T) { return 0; } };\nint u = H{}.g(n::S{});\n",
    ),
    Case::new(
        "nttp_type_concept",
        "fr1/nttp_type_concept.cpp",
        Rejects,
        "template <class T, void_t<typename T::X> *P = nullptr> concept C = true;\nstatic_assert(C<n::S>);\n",
    ),
    Case::new(
        "noexcept_fn",
        "fr1/noexcept_fn.cpp",
        Rejects,
        "template <class T> int f(T) noexcept(sizeof(void_t<typename T::X> *) > 0) { return 0; }\nint u = f(n::S{});\n",
    ),
];

/// §10 item 4, the coordinator's addition (Kiln WP-4210): K7 in a
/// partial specialisation's head, a class and a variable template. The
/// partial matches in both images and binds `T::X`. Since Kiln WP-4210
/// (pin `d3d1d6964`) Kiln substitutes the NTTP's type during the match
/// and, as clang, rejects the Nope twin (it selects the primary: no `v`).
/// Since WP-267 Slip compares what the match binds, so the wrong image
/// is rejected (`k7_partial_head_bindings_are_compared`).
pub const K7_PARTIAL: &[Case<'static>] = &[
    Case::new(
        "k7_partial_class",
        "fr1/k7_partial_class.cpp",
        Rejects,
        "template <class T, class Q, void *P> struct W {};\ntemplate <class T, void_t<typename T::X> *P> struct W<T, int, P> { static constexpr int v = 1; };\nint u = W<n::S, int, nullptr>::v;\n",
    ),
    Case::new(
        "k7_partial_var",
        "fr1/k7_partial_var.cpp",
        Rejects,
        "template <class T, class Q, void *P> constexpr int vw = 0;\ntemplate <class T, void_t<typename T::X> *P> constexpr int vw<T, int, P> = 1;\nstatic_assert(vw<n::S, int, nullptr> == 1);\n",
    ),
];

/// §10 item 4's raw-spelling controls: Mismatch by row.
pub const K7_CONTROLS: &[Case<'static>] = &[
    Case::new(
        "dc_nttp_default_raw",
        "dc_nttp_default_raw.cpp",
        Rejects,
        "template <class T, typename T::X *P = nullptr> struct DN {};\nDN<n::S> x;\n",
    ),
    Case::new(
        "redecl_fn_head_raw",
        "redecl_fn_head_raw.cpp",
        Rejects,
        "template <class T, typename T::X * = nullptr> int rf(T);\ntemplate <class T, typename T::X *> int rf(T) { return 0; }\nint u = rf(n::S{});\n",
    ),
    Case::new(
        "ne5",
        "probe/ne5.cpp",
        Rejects,
        "template <class T> int rn(T) noexcept(sizeof(typename T::X *) > 0);\ntemplate <class T> int rn(T) noexcept(sizeof(typename T::X *) > 0) { return 0; }\nint u = rn(n::S{});\n",
    ),
];

/// Fix round 3 (re-check d, F1): the K7 shape reached only through an
/// alias template's dependent default (`AD<T>`, whose default argument
/// `void_t<typename T::X>` the rename re-binds), in positions the
/// written `void_t` form of K7 shares: `noexcept` of a function template
/// (d16) and of a class template's member (d26), `explicit(...)` of a
/// constructor template (d27), an NTTP type (d28) and the `noexcept`
/// operator on such a member (d31). clang 19 rejects every Nope twin.
/// Kiln `d3d1d6964` rejects them too and keys a row `X -> n::S::X` to
/// the alias specialisation `AD<n::S>`; Kiln `89a60edbe` (this branch's
/// pin) accepts them and records nothing, so the wrong image verifies.
/// The tests over this set are ignored until the pin move that WP-270
/// carries (`docs/wp/WP-231.md`, "Merge order").
pub const ALIAS_DEFAULT: &[Case<'static>] = &[
    Case::new(
        "d16_noexcept",
        "fr1/d16_noexcept.cpp",
        Rejects,
        "template <class T, class U = void_t<typename T::X>> using AD = int;\ntemplate <class T> void h() noexcept(sizeof(AD<T>) > 0) {}\nvoid k() { h<n::S>(); }\n",
    ),
    Case::new(
        "d26_noexcept_member",
        "fr1/d26_noexcept_member.cpp",
        Rejects,
        "template <class T, class U = void_t<typename T::X>> using AD = int;\ntemplate <class T> struct W { int m() noexcept(sizeof(AD<T>) > 0) { return 0; } };\nint u = W<n::S>{}.m();\n",
    ),
    Case::new(
        "d27_explicit_ctor_tmpl",
        "fr1/d27_explicit_ctor_tmpl.cpp",
        Rejects,
        "template <class T, class U = void_t<typename T::X>> using AD = int;\nstruct W { template <class T> explicit(sizeof(AD<T>) > 0) W(T) {} };\nW w{n::S{}};\n",
    ),
    Case::new(
        "d28_nttp_type",
        "fr1/d28_nttp_type.cpp",
        Rejects,
        "template <class T, class U = void_t<typename T::X>> using AD = int;\ntemplate <class T, AD<T> *P = nullptr> struct DN {};\nDN<n::S> x;\n",
    ),
    Case::new(
        "d31_noexcept_operator",
        "fr1/d31_noexcept_operator.cpp",
        Rejects,
        "template <class T, class U = void_t<typename T::X>> using AD = int;\ntemplate <class T> struct O { void f() noexcept(sizeof(AD<T>) > 0) {} };\nbool b = noexcept(O<n::S>{}.f());\n",
    ),
];

/// [`ALIAS_DEFAULT`]'s controls: the same alias in positions Kiln
/// substitutes at every pin (a `sizeof` in a function body, d29; a return
/// type, d30; a local variable's type, d06). Mismatch by row.
pub const ALIAS_DEFAULT_CONTROLS: &[Case<'static>] = &[
    Case::new(
        "d29_body_sizeof",
        "fr1/d29_body_sizeof.cpp",
        Rejects,
        "template <class T, class U = void_t<typename T::X>> using AD = int;\ntemplate <class T> int f() { return sizeof(AD<T>); }\nint u = f<n::S>();\n",
    ),
    Case::new(
        "d30_return_type",
        "fr1/d30_return_type.cpp",
        Rejects,
        "template <class T, class U = void_t<typename T::X>> using AD = int;\ntemplate <class T> AD<T> f() { return 0; }\nint u = f<n::S>();\n",
    ),
    Case::new(
        "d06_fn_pattern",
        "fr1/d06_fn_pattern.cpp",
        Rejects,
        "template <class T, class U = void_t<typename T::X>> using AD = int;\ntemplate <class T> int f() { AD<T> v = 0; return v; }\nint u = f<n::S>();\n",
    ),
];

/// §10 item 5 (V3, class C4): partial-specialisation matching binds
/// `T::X`. Since WP-267 (WP-153 stage a) the substitution unit compares
/// that binding; the former limit was `partial-match-outcome-only`. The Nope twins
/// SFINAE to the primary, in clang and in Kiln.
pub const PARTIAL: &[Case<'static>] = &[
    Case::new(
        "p_partial_spec_args",
        "ps_class.cpp",
        Accepts,
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\ntemplate <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\nint u = PS<n::S>::v;\n",
    ),
    Case::new(
        "p_var_partial_spec_args",
        "ps_var.cpp",
        Accepts,
        "template <class T, class = void> constexpr int pv = 0;\ntemplate <class T> constexpr int pv<T, void_t<typename T::X>> = 0;\nint u = pv<n::S>;\n",
    ),
    Case::new(
        "c2_member_partial",
        "ps_member.cpp",
        Accepts,
        "template <class Q> struct Host {\n  template <class T, class = void> struct PS { static constexpr int v = 0; };\n  template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n};\nint u = Host<int>::PS<n::S>::v;\n",
    ),
    Case::new(
        "c3_partial_in_fn",
        "ps_in_fn.cpp",
        Accepts,
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\ntemplate <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\ntemplate <class U> int f() { return PS<U>::v; }\nint u = f<n::S>();\n",
    ),
    Case::new(
        "ps_macro",
        "ps_macro.cpp",
        Accepts,
        "#define MX(a) a\ntemplate <class T, class = void> struct PS { static constexpr int v = 0; };\ntemplate <class T> struct PS<T, void_t<MX(typename T::X)>> { static constexpr int v = 0; };\nint u = PS<n::S>::v;\n",
    ),
    Case::new(
        "ps_twice",
        "probe/tw1.cpp",
        Accepts,
        "template <class T, class = void, class = void> struct PS { static constexpr int v = 0; };\ntemplate <class T> struct PS<T, void_t<typename T::X>, void_t<typename T::X>> { static constexpr int v = 0; };\nint u = PS<n::S>::v;\n",
    ),
    // Re-check e of WP-231's merge round (SF1): the partial selected
    // through a plain alias (e14), by alias CTAD (e15, the route WP-231's
    // deleted guard G1 used to refuse), by plain CTAD (f01) and by
    // explicit arguments on a CTAD-shaped class (f02).
    Case::new(
        "e14_partial_through_alias",
        "fr1/e14_partial_through_alias.cpp",
        Accepts,
        "template <class T, class = void> struct PS { static constexpr int v = 1; };\ntemplate <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 2; };\ntemplate <class T> using PA = PS<T>;\nint u = PA<n::S>::v;\n",
    ),
    Case::new(
        "e15_partial_ctad",
        "fr1/e15_partial_ctad.cpp",
        Accepts,
        "template <class T, class = void> struct PG { PG(T) {} };\ntemplate <class T> struct PG<T, void_t<typename T::X>> { PG(T) {} int m; };\ntemplate <class T> using PGA = PG<T>;\nPGA g{n::S{}};\n",
    ),
    Case::new(
        "f01_partial_ctad_direct",
        "fr1/f01_partial_ctad_direct.cpp",
        Accepts,
        "template <class T, class = void> struct PG { PG(T) {} };\ntemplate <class T> struct PG<T, void_t<typename T::X>> { PG(T) {} int m; };\nPG g{n::S{}};\n",
    ),
    Case::new(
        "f02_partial_explicit_args",
        "fr1/f02_partial_explicit_args.cpp",
        Accepts,
        "template <class T, class = void> struct PG { PG(T) {} };\ntemplate <class T> struct PG<T, void_t<typename T::X>> { PG(T) {} int m; };\nPG<n::S> g{n::S{}};\n",
    ),
];

/// Class C1 (§9): one fixture per frame kind of Kiln's `FrameKind`
/// (`kiln_sema/src/templ/stack.rs`, read by `written_spec_key`) in which
/// `T::X` resolves. Each is decided (a row, a miss or a named cause)
/// unless the frame is pinned elsewhere (`PartialSpecDeduction`: item 5;
/// alias `BuildingDeductionGuides`: G1). The frames of C++26
/// reflection (`Annotation`, `MetaSubstitution`) are not covered here.
pub const FRAMES: &[Case<'static>] = &[
    Case::new(
        "f_class_instantiation",
        "fr1/f_class_instantiation.cpp",
        Rejects,
        "template <class T> struct C { void_t<typename T::X> *m; };\nC<n::S> c;\n",
    ),
    Case::new(
        "f_member_class",
        "fr1/f_member_class.cpp",
        Rejects,
        "template <class T> struct O { struct I { void_t<typename T::X> *m; }; };\nO<n::S>::I i;\n",
    ),
    Case::new(
        "f_member_function",
        "fr1/f_member_function.cpp",
        Rejects,
        "template <class T> struct O { int f() { void_t<typename T::X> *p = nullptr; return p ? 1 : 0; } };\nint u = O<n::S>{}.f();\n",
    ),
    Case::new(
        "f_exception_spec",
        "fr1/f_exception_spec.cpp",
        Rejects,
        "template <class T> struct O { void f() noexcept(sizeof(typename T::X *) > 0) {} };\nbool b = noexcept(O<n::S>{}.f());\n",
    ),
    Case::new(
        "f_function_spec",
        "fr1/f_function_spec.cpp",
        Rejects,
        "template <class T> int f() { void_t<typename T::X> *p = nullptr; return p ? 1 : 0; }\nint u = f<n::S>();\n",
    ),
    Case::new(
        "f_static_data_member",
        "fr1/f_static_data_member.cpp",
        Rejects,
        "template <class T> struct O { static const int v; };\ntemplate <class T> const int O<T>::v = sizeof(void_t<typename T::X> *);\nint u = O<n::S>::v;\n",
    ),
    Case::new(
        "f_alias_template",
        "fr1/f_alias_template.cpp",
        Rejects,
        "template <class T> using A = void_t<typename T::X> *;\nA<n::S> a;\n",
    ),
    Case::new(
        "f_enum",
        "fr1/f_enum.cpp",
        Rejects,
        "template <class T> struct O { enum E : int { e = sizeof(void_t<typename T::X> *) }; };\nint u = O<n::S>::e;\n",
    ),
    Case::new(
        "f_nsdmi",
        "fr1/f_nsdmi.cpp",
        Rejects,
        "template <class T> struct O { int m = sizeof(void_t<typename T::X> *); };\nO<n::S> o;\n",
    ),
    Case::new(
        "f_default_template_arg",
        "inst_class_default.cpp",
        Rejects,
        "template <class T, class = void_t<typename T::X>> struct CD {};\nCD<n::S> x;\n",
    ),
    Case::new(
        "f_default_function_arg",
        "fr1/f_default_function_arg.cpp",
        Rejects,
        "template <class T> int f(T, int = sizeof(void_t<typename T::X> *)) { return 0; }\nint u = f(n::S{});\n",
    ),
    Case::new(
        "f_default_arg_checking",
        "dc_ttp_default.cpp",
        Rejects,
        "template <void *> struct Arg {};\ntemplate <class T, template <void_t<typename T::X> *> class TT = Arg> struct DT {};\nDT<n::S> x;\n",
    ),
    Case::new(
        "f_var_template_instantiation",
        "fr1/f_var_template_instantiation.cpp",
        Rejects,
        "template <class T> void_t<typename T::X> *v = nullptr;\nauto u = v<n::S>;\n",
    ),
    Case::new(
        "f_var_template_init",
        "fr1/f_var_template_init.cpp",
        Rejects,
        "template <class T> int v = sizeof(void_t<typename T::X> *);\nint u = v<n::S>;\n",
    ),
    Case::new(
        "f_deduced_arg_substitution",
        "fr1/f_deduced_arg_substitution.cpp",
        Accepts,
        "template <class T> constexpr int f(T, void_t<typename T::X> * = nullptr) { return 1; }\nconstexpr int f(...) { return 2; }\nint u = f(n::S{});\n",
    ),
    Case::new(
        "f_explicit_arg_substitution",
        "fr1/f_explicit_arg_substitution.cpp",
        Accepts,
        "template <class T> constexpr void_t<typename T::X> *g(int) { return nullptr; }\ntemplate <class T> constexpr int g(...) { return 2; }\nauto u = g<n::S>(0);\n",
    ),
    Case::new(
        "f_constraints_check",
        "fr1/f_constraints_check.cpp",
        Accepts,
        "template <class T> requires (sizeof(void_t<typename T::X> *) > 0) constexpr int f(T) { return 1; }\nconstexpr int f(...) { return 2; }\nint u = f(n::S{});\n",
    ),
    Case::new(
        "f_concept_check",
        "fr1/f_concept_check.cpp",
        Accepts,
        "template <class T> concept C = sizeof(void_t<typename T::X> *) > 0;\nbool b = C<n::S>;\n",
    ),
    Case::new(
        "f_requirement",
        "fr1/f_requirement.cpp",
        Accepts,
        "template <class T> concept C = requires { sizeof(void_t<typename T::X> *); };\nbool b = C<n::S>;\n",
    ),
    Case::new(
        "f_prior_arg_substitution",
        "fr1/f_prior_arg_substitution.cpp",
        Rejects,
        "template <class T, typename T::X *P> struct C {};\nC<n::S, nullptr> c;\n",
    ),
    Case::new(
        "f_building_guides_class",
        "bg_member_guide_outer.cpp",
        Rejects,
        "template <class T> struct O {\n  template <class U> struct I { I(U, void *) {} };\n  template <class U> I(U, void_t<typename T::X> *) -> I<U>;\n};\nO<n::S>::I i{1, nullptr};\n",
    ),
    Case::new(
        "f_partial_ordering_ttp",
        "ttp_head.cpp",
        Rejects,
        "template <void *> struct Arg {};\ntemplate <class T, template <void_t<typename T::X> *> class TT> struct H {};\nH<n::S, Arg> h;\n",
    ),
    Case::new(
        "f_lambda_substitution",
        "fr1/f_lambda_substitution.cpp",
        Rejects,
        "template <class T> int f() { return [] { void_t<typename T::X> *p = nullptr; return p ? 1 : 0; }(); }\nint u = f<n::S>();\n",
    ),
];

/// The L-set limit (§3.4): `swap/pre.cpp` and `swap/post.cpp`, with
/// `swap/swap.h`, byte for byte (`PROOF` off). Rules: relocate
/// `n1::A => n2`, `n2::B => n1`.
pub const SWAP_H: &str = include_str!("../../../../docs/design/notes/231r-cxx/swap/swap.h");
pub const SWAP_PRE: &str = include_str!("../../../../docs/design/notes/231r-cxx/swap/pre.cpp");
pub const SWAP_POST: &str = include_str!("../../../../docs/design/notes/231r-cxx/swap/post.cpp");

/// Class C4 (§9): `body` with each `void_t<typename T::X>` (or of `U`)
/// written `n` times (`void_t<typename T::X, typename T::X>`), each
/// occurrence through `MX` when `macro`. `None` when the body has no
/// such argument to repeat, is macro-written already, or repeats a list.
pub fn written_times(body: &str, n: usize, macro_: bool) -> Option<String> {
    if body.contains("#define MX") {
        // Already macro-written: a repeated argument would split the
        // macro's argument at its comma.
        return None;
    }
    let mut out = String::new();
    let mut rest = body;
    let mut any = false;
    while let Some(i) = rest.find("void_t<typename ") {
        let start = i + "void_t<".len();
        let Some(len) = rest[start..].find('>') else { break };
        let arg = &rest[start..start + len];
        if arg.contains(',') {
            return None;
        }
        out.push_str(&rest[..start]);
        let one = if macro_ { format!("MX({arg})") } else { arg.to_owned() };
        out.push_str(&vec![one; n].join(", "));
        rest = &rest[start + len..];
        any = true;
    }
    if !any {
        return None;
    }
    out.push_str(rest);
    Some(if macro_ { format!("#define MX(a) a\n{out}") } else { out })
}
