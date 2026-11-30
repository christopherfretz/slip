#!/usr/bin/env python3
"""Generates the pair tests of WP-106 (`spec/digest-kinds.md` §4 & §7.3,
types needing templates/expressions, qualifiers, template names, template
arguments, and Items 1-5 & 7) under `crates/slip_digest/tests/`.

Run from anywhere: `python3 crates/slip_digest/tests/gen/types.py`.
Writes every directory below (`t.cpp` and `expect.txt`) and removes nothing;
the generated directories are committed.

Note: `side.h` defines `#define B 1` on side B, so never name a C++
identifier `B` in generated sources.
"""

import os

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)

TESTS = []


def t(root, short, row, a, b, expect=None, **opts):
    if expect is None:
        expect = [] if root == "equal" else ["changed v"]
    TESTS.append((root, short, row, a, b, expect, opts))


def differ(short, row, a, b, expect=None, **opts):
    t("differ", short, row, a, b, expect, **opts)


def equal(short, row, a, b, **opts):
    t("equal", short, row, a, b, [], **opts)


def indet(short, row, a, expect, **opts):
    t("indeterminate", short, row, a, None, expect, **opts)


# ===========================================================================
# §4.3 AddrSpace
# ===========================================================================
differ(
    "AddrSpace", "0",
    "__attribute__((address_space(1))) int *v;",
    "__attribute__((address_space(2))) int *v;",
    note="§4.3 AddrSpace `0`: address space word 1 against 2.",
)

# ===========================================================================
# §4.3 BuiltinType (the four placeholder types of expressions)
# ===========================================================================
differ(
    "BuiltinType", "Dependent",
    "template <class T> void f(T t) { (void)(t + t); }",
    "template <class T> void f(T t) { (void)0; }",
    ["changed template <class> void f(type-parameter-0-0)"],
    note="§4.3 BuiltinType `Dependent`: dependent expression type against int.",
)
differ(
    "BuiltinType", "Overload",
    "template <class T> void f(M m, T t) { m.h(t); }",
    "template <class T> void f(M m, T t) { m.u(t); }",
    ["changed template <class> void f(M, type-parameter-0-0)"],
    pre="struct M { void h(int); void h(long); void u(int); };",
    note="§4.3 BuiltinType `Overload`: overloaded member access against single member.",
)
differ(
    "BuiltinType", "BoundMember",
    "void f(M m) { m.h(0); }",
    "void f(M m) { m.s(0); }",
    ["changed f(M)"],
    pre="struct M { void h(int); static void s(int); };",
    note="§4.3 BuiltinType `BoundMember`: non-static member access against static.",
)
differ(
    "BuiltinType", "BuiltinFn",
    "long f(long x) { return __builtin_expect(x, 1); }",
    "long f(long x) { return g(x, 1); }",
    ["changed f(long)"],
    pre="long g(long, long);",
    note="§4.3 BuiltinType `BuiltinFn`: builtin function callee against normal function.",
)

# ===========================================================================
# §4.3 ConstArray
# ===========================================================================
equal(
    "ConstArray", "size_expr",
    "int v[4];",
    "int v[2 + 2];",
    note="§4.3 ConstArray `size_expr`: sugar bound expression.",
)

# ===========================================================================
# §4.3 TypeFlags / TypeNode (contains-error on a compound type)
# ===========================================================================
indet(
    "TypeFlags", "0-contains-error",
    "decltype(undeclared) *v;",
    ["indeterminate v"],
    errors=True,
    note="§4.3 TypeFlags `0-contains-error`: pointer to error type.",
)
indet(
    "TypeNode", "flags-contains-error",
    "decltype(undeclared) *v;",
    ["indeterminate v"],
    errors=True,
    note="§4.3 TypeNode `flags-contains-error`: pointer to error type.",
)

# ===========================================================================
# §4.3 ExprOperand
# ===========================================================================
equal(
    "ExprOperand", "Expr",
    "template <int N> struct S { int a[N]; };",
    "template <int M> struct S { int a[M]; };",
    note="§4.3 ExprOperand `Expr`: sugar; canonical holds `Profile`.",
)
equal(
    "ExprOperand", "Expr.0",
    "template <int N> struct S { int a[N + 1]; };",
    "template <int M> struct S { int a[M + 1]; };",
    note="§4.3 ExprOperand `Expr.0`: sugar expression operand.",
)
differ(
    "ExprOperand", "Profile",
    "template <int N> struct S { int a[N]; };",
    "template <int N> struct S { int a[4]; };",
    ["changed S::a"],
    note="§4.3 ExprOperand `Profile`: dependent array bound profile against constant bound.",
)
differ(
    "ExprOperand", "Profile.0",
    "template <int N> struct S { int a[N]; };",
    "template <int N> struct S { int a[N + 1]; };",
    ["changed S::a"],
    note="§4.3 ExprOperand `Profile.0`: two different bound profiles.",
)

# ===========================================================================
# §4.4 ProfileEntry
# ===========================================================================
differ(
    "ProfileEntry", "first_expr",
    "template <int N> struct S { int a[N + 1]; };",
    "template <int N> struct S { int a[N + 2]; };",
    ["changed S::a"],
    note="§4.4 ProfileEntry `first_expr`: profile walked from its first expression.",
)

# ===========================================================================
# §4.3 TypeOfOperand
# ===========================================================================
equal(
    "TypeOfOperand", "Expr",
    "__typeof__(a) v;",
    "int v;",
    pre="int a;",
    note="§4.3 TypeOfOperand `Expr`: non-dependent typeof(expr) is sugar.",
)
equal(
    "TypeOfOperand", "Expr.0",
    "__typeof__(a) v;",
    "__typeof__(b) v;",
    pre="int a, b;",
    note="§4.3 TypeOfOperand `Expr.0`: two expressions of same type in typeof.",
)
equal(
    "TypeOfOperand", "Type",
    "__typeof__(int) v;",
    "int v;",
    note="§4.3 TypeOfOperand `Type`: typeof(type) is sugar.",
)
equal(
    "TypeOfOperand", "Type.0",
    "__typeof__(I) v;",
    "__typeof__(int) v;",
    pre="using I = int;",
    note="§4.3 TypeOfOperand `Type.0`: typeof(typedef) against typeof(int).",
)
differ(
    "TypeOfOperand", "Profile",
    "template <class T> struct S { T x; __typeof__(x) m; };",
    "template <class T> struct S { T x; T m; };",
    ["changed S::m"],
    note="§4.3 TypeOfOperand `Profile`: dependent typeof(expr) against plain T.",
)
differ(
    "TypeOfOperand", "Profile.0",
    "template <class T> struct S { T x; __typeof__(x) m; };",
    "template <class T> struct S { T x; __typeof__(x + 1) m; };",
    ["changed S::m"],
    note="§4.3 TypeOfOperand `Profile.0`: two dependent typeof expression profiles.",
)

# ===========================================================================
# §4.3 TypeAttrKind (the 5 kinds Kiln constructs as TypeView::Attributed)
# ===========================================================================
equal(
    "TypeAttrKind", "Nonnull",
    "int *_Nonnull v;",
    "int *v;",
    note="§4.3 TypeAttrKind `Nonnull`: sugar.",
)
equal(
    "TypeAttrKind", "Nullable",
    "int *_Nullable v;",
    "int *v;",
    note="§4.3 TypeAttrKind `Nullable`: sugar.",
)
equal(
    "TypeAttrKind", "NullUnspecified",
    "int *_Null_unspecified v;",
    "int *v;",
    note="§4.3 TypeAttrKind `NullUnspecified`: sugar.",
)
equal(
    "TypeAttrKind", "NullableResult",
    "int *_Nullable_result (*v)();",
    "int *(*v)();",
    note="§4.3 TypeAttrKind `NullableResult`: sugar.",
)
equal(
    "TypeAttrKind", "CallingConv",
    "void (__attribute__((cdecl)) *v)();",
    "void (*v)();",
    note="§4.3 TypeAttrKind `CallingConv`: default calling convention is Attributed sugar.",
)

# ===========================================================================
# §4.3 UnaryTransformKind (all 16 rows, cyclic pairs)
# ===========================================================================
UNARY_TRANSFORMS = [
    ("AddLvalueReference", "__add_lvalue_reference"),
    ("AddPointer", "__add_pointer"),
    ("AddRvalueReference", "__add_rvalue_reference"),
    ("Decay", "__decay"),
    ("MakeSigned", "__make_signed"),
    ("MakeUnsigned", "__make_unsigned"),
    ("RemoveAllExtents", "__remove_all_extents"),
    ("RemoveConst", "__remove_const"),
    ("RemoveCv", "__remove_cv"),
    ("RemoveCvref", "__remove_cvref"),
    ("RemoveExtent", "__remove_extent"),
    ("RemovePointer", "__remove_pointer"),
    ("RemoveReference", "__remove_reference_t"),
    ("RemoveRestrict", "__remove_restrict"),
    ("RemoveVolatile", "__remove_volatile"),
    ("UnderlyingType", "__underlying_type"),
]
for i, (row, kw) in enumerate(UNARY_TRANSFORMS):
    _, other_kw = UNARY_TRANSFORMS[(i + 1) % len(UNARY_TRANSFORMS)]
    differ(
        "UnaryTransformKind", row,
        f"template <class T> struct S {{ {kw}(T) m; }};",
        f"template <class T> struct S {{ {other_kw}(T) m; }};",
        ["changed S::m"],
        note=f"§4.3 UnaryTransformKind `{row}`: `{kw}(T)` against `{other_kw}(T)`.",
    )

# ===========================================================================
# §4.3 TypeView
# ===========================================================================
# BitInt
differ("TypeView", "BitInt", "_BitInt(17) v;", "int v;",
       note="§4.3 TypeView `BitInt`: `_BitInt(17)` against `int`.")
differ("TypeView", "BitInt.signed", "_BitInt(17) v;", "unsigned _BitInt(17) v;",
       note="§4.3 TypeView `BitInt.signed`: signed against unsigned.")
differ("TypeView", "BitInt.width", "_BitInt(17) v;", "_BitInt(19) v;",
       note="§4.3 TypeView `BitInt.width`: width 17 against 19.")

# DependentBitInt
differ("TypeView", "DependentBitInt",
       "template <int N> struct S { void (*m)(_BitInt(N), int); };",
       "template <int N> struct S { void (*m)(int, _BitInt(N)); };",
       ["changed S::m", "indeterminate S::m::<operands>"],
       note="§4.3 TypeView `DependentBitInt`.")
differ("TypeView", "DependentBitInt.signed",
       "template <int N> struct S { _BitInt(N) m; };",
       "template <int N> struct S { unsigned _BitInt(N) m; };",
       ["changed S::m", "indeterminate S::m::<operands>"],
       note="§4.3 TypeView `DependentBitInt.signed`.")
differ("TypeView", "DependentBitInt.width",
       "template <int N> struct S { _BitInt(N) m; };",
       "template <int N> struct S { _BitInt(N + 1) m; };",
       ["changed S::m", "indeterminate S::m::<operands>"],
       note="§4.3 TypeView `DependentBitInt.width`.")

# VariableArray (GNU VLA extension in C++)
indet("TypeView", "VariableArray", "void f(int n) { int a[n]; }", ["indeterminate f(int)", "indeterminate f(int)::<operands>"],
      note="§4.3 TypeView `VariableArray`: GNU VLA extension is unsupported.")
indet("TypeView", "VariableArray.elem", "void f(int n) { int a[n]; }", ["indeterminate f(int)", "indeterminate f(int)::<operands>"],
      note="§4.3 TypeView `VariableArray.elem`: unsupported.")
indet("TypeView", "VariableArray.size", "void f(int n) { int a[n]; }", ["indeterminate f(int)", "indeterminate f(int)::<operands>"],
      note="§4.3 TypeView `VariableArray.size`: unsupported.")

# DependentSizedArray
differ("TypeView", "DependentSizedArray",
       "template <int N> struct S { int m[N]; };",
       "template <int N> struct S { int m[4]; };",
       ["changed S::m"],
       note="§4.3 TypeView `DependentSizedArray`.")
differ("TypeView", "DependentSizedArray.elem",
       "template <int N> struct S { int m[N]; };",
       "template <int N> struct S { long m[N]; };",
       ["changed S::m"],
       note="§4.3 TypeView `DependentSizedArray.elem`.")
differ("TypeView", "DependentSizedArray.size",
       "template <int N> struct S { int m[N]; };",
       "template <int N> struct S { int m[N + 1]; };",
       ["changed S::m"],
       note="§4.3 TypeView `DependentSizedArray.size`.")

# UnresolvedUsing
differ("TypeView", "UnresolvedUsing",
       "template <class T> struct S : T { using typename T::a; a m; };",
       "template <class T> struct S : T { using typename T::a; int m; };",
       ["changed S::m"],
       note="§4.3 TypeView `UnresolvedUsing`.")
differ("TypeView", "UnresolvedUsing.0",
       "template <class T> struct S : T { using typename T::a; using typename T::b; a m; };",
       "template <class T> struct S : T { using typename T::a; using typename T::b; b m; };",
       ["changed S::m"],
       note="§4.3 TypeView `UnresolvedUsing.0`: two unresolved using-declarations.")

# Paren.0
equal("TypeView", "Paren.0", "int (*v);", "int ((*v));",
      note="§4.3 TypeView `Paren.0`: nested declarator parentheses.")

# DependentVector
differ("TypeView", "DependentVector",
       "template <int N> struct S { typedef int V __attribute__((vector_size(N))); V m; };",
       "template <int N> struct S { typedef int V; V m; };",
       ["changed S::V", "changed S::m"],
       note="§4.3 TypeView `DependentVector`.")
differ("TypeView", "DependentVector.elem",
       "template <int N> struct S { typedef int V __attribute__((vector_size(N))); V m; };",
       "template <int N> struct S { typedef long V __attribute__((vector_size(N))); V m; };",
       ["changed S::V", "changed S::m"],
       note="§4.3 TypeView `DependentVector.elem`.")
differ("TypeView", "DependentVector.size",
       "template <int N> struct S { typedef int V __attribute__((vector_size(N))); V m; };",
       "template <int N> struct S { typedef int V __attribute__((vector_size(N + 4))); V m; };",
       ["changed S::V", "changed S::m"],
       note="§4.3 TypeView `DependentVector.size`.")
differ("TypeView", "DependentVector.kind",
       "template <int N> struct S { typedef int V __attribute__((vector_size(N))); V m; };",
       "template <int N> struct S { typedef int V __attribute__((ext_vector_type(N))); V m; };",
       ["changed S::V", "changed S::m"],
       note="§4.3 TypeView `DependentVector.kind`: Generic against Ext.")

# DependentAddrSpace
differ("TypeView", "DependentAddrSpace",
       "template <int N> struct S { __attribute__((address_space(N))) int *m; };",
       "template <int N> struct S { int *m; };",
       ["changed S::m"],
       note="§4.3 TypeView `DependentAddrSpace`.")
differ("TypeView", "DependentAddrSpace.pointee",
       "template <int N> struct S { __attribute__((address_space(N))) int *m; };",
       "template <int N> struct S { __attribute__((address_space(N))) long *m; };",
       ["changed S::m"],
       note="§4.3 TypeView `DependentAddrSpace.pointee`.")
differ("TypeView", "DependentAddrSpace.space",
       "template <int N> struct S { __attribute__((address_space(N))) int *m; };",
       "template <int N> struct S { __attribute__((address_space(N + 1))) int *m; };",
       ["changed S::m"],
       note="§4.3 TypeView `DependentAddrSpace.space`.")

# Using sugar
equal("TypeView", "Using.shadow",
      "S v;",
      "b::S v;",
      pre="namespace a { struct S {}; } namespace b { using a::S; } using a::S;",
      note="§4.3 TypeView `Using.shadow`: two using-shadows for one class.")
equal("TypeView", "Using.underlying",
      "S v;",
      "a::S v;",
      pre="namespace a { struct S {}; } using a::S;",
      note="§4.3 TypeView `Using.underlying`: using-type against underlying.")

# Elaborated sugar
equal("TypeView", "Elaborated.keyword", "struct S v;", "class S v;", pre="struct S {};",
      note="§4.3 TypeView `Elaborated.keyword`: struct against class.")
equal("TypeView", "Elaborated.nns", "n::S v;", "::n::S v;", pre="namespace n { struct S {}; }",
      note="§4.3 TypeView `Elaborated.nns`: qualified against globally qualified.")
equal("TypeView", "Elaborated.named", "struct S v;", "T v;", pre="struct S {}; using T = S;",
      note="§4.3 TypeView `Elaborated.named`: elaborated against typedef.")

# QualifiedArray sugar
equal("TypeView", "QualifiedArray", "extern const A v;", "extern const int v[4];", pre="using A = int[4];",
      note="§4.3 TypeView `QualifiedArray`: cv on array typedef against element cv.")
equal("TypeView", "QualifiedArray.quals", "extern const volatile A v;", "extern volatile const int v[4];",
      pre="using A = int[4];",
      note="§4.3 TypeView `QualifiedArray.quals`: cv-qualifiers on array sugar.")
equal("TypeView", "QualifiedArray.base", "extern const A v;", "extern const Q v;",
      pre="using A = int[4]; using Q = int[4];",
      note="§4.3 TypeView `QualifiedArray.base`: two array typedefs under const.")

# TemplateTypeParm (sugar)
equal("TypeView", "TemplateTypeParm",
      "template <class T> struct S { T m; };",
      "template <class U> struct S { U m; };",
      note="§4.3 TypeView `TemplateTypeParm`: parameter rename is sugar.")
equal("TypeView", "TemplateTypeParm.0",
      "template <class T> void f(T);",
      "template <class U> void f(U);",
      note="§4.3 TypeView `TemplateTypeParm.0`: parameter decl is sugar.")

# CanonTemplateTypeParm
differ("TypeView", "CanonTemplateTypeParm",
       "template <class T> struct S { T m; };",
       "template <class T> struct S { int m; };",
       ["changed S::m"],
       note="§4.3 TypeView `CanonTemplateTypeParm`.")
differ("TypeView", "CanonTemplateTypeParm.depth",
       "template <class T> struct O { template <class U> struct S { T m; }; };",
       "template <class T> struct O { template <class U> struct S { U m; }; };",
       ["changed O::S::m"],
       note="§4.3 TypeView `CanonTemplateTypeParm.depth`: depth 0 against depth 1.")
differ("TypeView", "CanonTemplateTypeParm.index",
       "template <class T, class U> struct S { T m; };",
       "template <class T, class U> struct S { U m; };",
       ["changed S::m"],
       note="§4.3 TypeView `CanonTemplateTypeParm.index`: index 0 against index 1.")
differ("TypeView", "CanonTemplateTypeParm.pack",
       "template <class... Us> struct O { template <class T> struct S { void (*m)(Pair<T, Us>...); }; };",
       "template <class... Us> struct O { template <class... T> struct S { void (*m)(Pair<T, Us>...); }; };",
       ["changed O", "added O::S", "added O::S::m", "removed O::S", "removed O::S::m"],
       pre="template <class X, class Y> struct Pair {};",
       note="§4.3 TypeView `CanonTemplateTypeParm.pack`: non-pack against pack inside same PackExpansion.")

# SubstTemplateTypeParm (sugar)
equal("TypeView", "SubstTemplateTypeParm",
      "Box<int>::R v;",
      "int v;",
      pre="template <class T> struct Box { using R = T; }; Box<int> keep;",
      note="§4.3 TypeView `SubstTemplateTypeParm`: sugar over replacement.")
equal("TypeView", "SubstTemplateTypeParm.replacement",
      "Box<I>::R v;",
      "Box<int>::R v;",
      pre="using I = int; template <class T> struct Box { using R = T; };",
      note="§4.3 TypeView `SubstTemplateTypeParm.replacement`: sugared against canonical replacement.")
equal("TypeView", "SubstTemplateTypeParm.associated",
      "Box1<int>::R v;",
      "Box2<int>::R v;",
      pre="template <class T> struct Box1 { using R = T; }; template <class T> struct Box2 { using R = T; }; Box1<int> k1; Box2<int> k2;",
      note="§4.3 TypeView `SubstTemplateTypeParm.associated`: two templates yielding int.")
equal("TypeView", "SubstTemplateTypeParm.index",
      "Box<int, int>::R1 v;",
      "Box<int, int>::R2 v;",
      pre="template <class T, class U> struct Box { using R1 = T; using R2 = U; };",
      note="§4.3 TypeView `SubstTemplateTypeParm.index`: index 0 against index 1 yielding int.")
equal("TypeView", "SubstTemplateTypeParm.pack_index",
      "Box<int, int>::R v;",
      "void (*v)(int, int);",
      pre="template <class... Ts> struct Box { using R = void (*)(Ts...); }; Box<int, int> keep;",
      note="§4.3 TypeView `SubstTemplateTypeParm.pack_index`: substituted pack elements equal plain types.")

# SubstTemplateTypeParmPack
SUBST_PACK_PRE = (
    "template <class X, class Y> struct Pair {};\n"
    "template <class... Ts> struct S1 { template <class... Us> void f(Pair<Ts, Us>...); };\n"
    "template <class... Ts> struct S2 { template <class... Us> void f(Pair<Ts, Us>...); };"
)
differ("TypeView", "SubstTemplateTypeParmPack",
       "template <class... Ts> struct S { template <class... Us> void f(Pair<Ts, Us>...); };\ntemplate struct S<int, long>;",
       "template <class... Ts> struct S { template <class... Us> void f(Pair<int, Us>...); };\ntemplate struct S<int, long>;",
       ["changed S",
        "changed S<int, long>",
        "removed template <class...> void S::f(Pair<type-parameter-0-0, type-parameter-1-0>...)",
        "added template <class...> void S::f(Pair<int, type-parameter-1-0>...)",
        "removed template <class...> void S<int, long>::f(Pair<Ts, type-parameter-0-0>...)",
        "added template <class...> void S<int, long>::f(Pair<int, type-parameter-0-0>...)"],
       pre="template <class X, class Y> struct Pair {};",
       note="§4.3 TypeView `SubstTemplateTypeParmPack`: kept substituted pack against plain int.")
differ("TypeView", "SubstTemplateTypeParmPack.associated",
       "template <class... As> struct Outer { template <class... Cs> void g() { auto lam = []<class... Ds>(Pair<As, Ds>...) {}; } };\ntemplate void Outer<int, long>::g<int, long>();",
       "template <class... As> struct Outer { template <class... Cs> void g() { auto lam = []<class... Ds>(Pair<Cs, Ds>...) {}; } };\ntemplate void Outer<int, long>::g<int, long>();",
       ["changed template <class...> void Outer::g()", "changed Outer<int, long>::g<int, long>()"],
       pre="template <class X, class Y> struct Pair {};",
       note="§4.3 TypeView `SubstTemplateTypeParmPack.associated`: isolated Outer against Outer::g in Outer<int, long>::g<int, long>().")
differ("TypeView", "SubstTemplateTypeParmPack.index",
       "template <class... As, class... Bs> void f(void(*)(As...), void(*)(Bs...)) { auto g = []<class... Cs>(Pair<As, Cs>...) {}; }\ntemplate void f(void(*)(int, long), void(*)(int, long));",
       "template <class... As, class... Bs> void f(void(*)(As...), void(*)(Bs...)) { auto g = []<class... Cs>(Pair<Bs, Cs>...) {}; }\ntemplate void f(void(*)(int, long), void(*)(int, long));",
       ["changed template <class..., class...> void f(void (*)(type-parameter-0-0...), void (*)(type-parameter-0-1...))",
        "changed f<int, long, int, long>(void (*)(int, long), void (*)(int, long))"],
       pre="template <class X, class Y> struct Pair {};",
       note="§4.3 TypeView `SubstTemplateTypeParmPack.index`: index 0 against index 1 on same associated template.")
differ("TypeView", "SubstTemplateTypeParmPack.pack",
       "template struct S1<int, long>;",
       "template struct S1<int, double>;",
       ["added S1<int, double>",
        "added template <class...> void S1<int, double>::f(Pair<Ts, type-parameter-0-0>...)",
        "removed S1<int, long>",
        "removed template <class...> void S1<int, long>::f(Pair<Ts, type-parameter-0-0>...)"],
       pre=SUBST_PACK_PRE,
       note="§4.3 TypeView `SubstTemplateTypeParmPack.pack`: pack <int, long> against <int, double>.")

# TemplateSpecialization
differ("TypeView", "TemplateSpecialization",
       "template <class T> struct S { A<T> m; };",
       "template <class T> struct S { T m; };",
       ["changed S::m"],
       pre="template <class T> struct A {};",
       note="§4.3 TypeView `TemplateSpecialization`.")
differ("TypeView", "TemplateSpecialization.name",
       "template <class T> struct S { A<T> m; };",
       "template <class T> struct S { K<T> m; };",
       ["changed S::m"],
       pre="template <class T> struct A {}; template <class T> struct K {};",
       note="§4.3 TypeView `TemplateSpecialization.name`.")
differ("TypeView", "TemplateSpecialization.args",
       "template <class T> struct S { A<T, int> m; };",
       "template <class T> struct S { A<T, long> m; };",
       ["changed S::m"],
       pre="template <class T, class U> struct A {};",
       note="§4.3 TypeView `TemplateSpecialization.args`.")
equal("TypeView", "TemplateSpecialization.underlying",
      "template <> struct A<int> { A *p; };",
      "template <> struct A<int> { A<int> *p; };",
      pre="template <class T> struct A {};",
      note="§4.3 TypeView `TemplateSpecialization.underlying`: non-dependent spec sugar against record.")
equal("TypeView", "TemplateSpecialization.alias",
      "Box<int>::R v;",
      "int v;",
      pre="template <class T> struct Box { template <class U> using Id = U; using R = Id<T>; }; Box<int> keep;",
      note="§4.3 TypeView `TemplateSpecialization.alias`: alias template specialisation is sugar (§4.2 rule 2).")

# InjectedClassName (sugar)
equal("TypeView", "InjectedClassName",
      "template <class T> struct S { S *p; };",
      "template <class T> struct S { S<T> *p; };",
      note="§4.3 TypeView `InjectedClassName`: injected name against S<T>.")
equal("TypeView", "InjectedClassName.pattern",
      "template <class T> struct S { S &self(); };",
      "template <class T> struct S { S<T> &self(); };",
      note="§4.3 TypeView `InjectedClassName.pattern`: sugar.")
equal("TypeView", "InjectedClassName.injected",
      "template <class T> struct S { using Self = S; };",
      "template <class T> struct S { using Self = S<T>; };",
      note="§4.3 TypeView `InjectedClassName.injected`: sugar.")

# DependentName
differ("TypeView", "DependentName",
       "template <class T> struct S { typename T::x m; };",
       "template <class T> struct S { T m; };",
       ["changed S::m"],
       note="§4.3 TypeView `DependentName`.")
differ("TypeView", "DependentName.keyword",
       "template <class T> struct S { typename T::x m; };",
       "template <class T> struct S { struct T::x m; };",
       ["changed S::m"],
       note="§4.3 TypeView `DependentName.keyword`: typename against struct.")
differ("TypeView", "DependentName.nns",
       "template <class T, class U> struct S { typename T::x m; };",
       "template <class T, class U> struct S { typename U::x m; };",
       ["changed S::m"],
       note="§4.3 TypeView `DependentName.nns`.")
differ("TypeView", "DependentName.name",
       "template <class T> struct S { typename T::x m; };",
       "template <class T> struct S { typename T::y m; };",
       ["changed S::m"],
       note="§4.3 TypeView `DependentName.name`.")

# DependentTemplateSpecialization
differ("TypeView", "DependentTemplateSpecialization",
       "template <class T> struct S { typename T::template x<int> m; };",
       "template <class T> struct S { typename T::x m; };",
       ["changed S::m"],
       note="§4.3 TypeView `DependentTemplateSpecialization`.")
differ("TypeView", "DependentTemplateSpecialization.keyword",
       "template <class T> struct S { typename T::template x<int> m; };",
       "template <class T> struct S { struct T::template x<int> m; };",
       ["changed S::m"],
       note="§4.3 TypeView `DependentTemplateSpecialization.keyword`: typename against struct.")
differ("TypeView", "DependentTemplateSpecialization.nns",
       "template <class T, class U> struct S { typename T::template x<int> m; };",
       "template <class T, class U> struct S { typename U::template x<int> m; };",
       ["changed S::m"],
       note="§4.3 TypeView `DependentTemplateSpecialization.nns`.")
differ("TypeView", "DependentTemplateSpecialization.name",
       "template <class T> struct S { typename T::template x<int> m; };",
       "template <class T> struct S { typename T::template y<int> m; };",
       ["changed S::m"],
       note="§4.3 TypeView `DependentTemplateSpecialization.name`.")
differ("TypeView", "DependentTemplateSpecialization.args",
       "template <class T> struct S { typename T::template x<int> m; };",
       "template <class T> struct S { typename T::template x<long> m; };",
       ["changed S::m"],
       note="§4.3 TypeView `DependentTemplateSpecialization.args`.")

# PackExpansion
differ("TypeView", "PackExpansion",
       "template <class... Ts> struct S { void (*m)(Ts...); };",
       "template <class... Ts> struct S { void (*m)(); };",
       ["changed S::m"],
       note="§4.3 TypeView `PackExpansion`.")
differ("TypeView", "PackExpansion.pattern",
       "template <class... Ts> struct S { void (*m)(Ts...); };",
       "template <class... Ts> struct S { void (*m)(Ts*...); };",
       ["changed S::m"],
       note="§4.3 TypeView `PackExpansion.pattern`.")

# PackIndexing (C++26)
differ("TypeView", "PackIndexing",
       "template <class... Ts> struct S { Ts...[0] m; };",
       "template <class... Ts> struct S { int m; };",
       ["changed S::m"],
       std="c++26",
       note="§4.3 TypeView `PackIndexing`.")
differ("TypeView", "PackIndexing.pattern",
       "template <class... Ts> struct O { template <class... Us> struct S { Ts...[0] m; }; };",
       "template <class... Ts> struct O { template <class... Us> struct S { Us...[0] m; }; };",
       ["changed O::S::m"],
       std="c++26",
       note="§4.3 TypeView `PackIndexing.pattern`: outer pack against inner pack.")
differ("TypeView", "PackIndexing.index",
       "template <class... Ts> struct S { Ts...[0] m; };",
       "template <class... Ts> struct S { Ts...[1] m; };",
       ["changed S::m"],
       std="c++26",
       note="§4.3 TypeView `PackIndexing.index`: index 0 against 1.")
equal("TypeView", "PackIndexing.selected",
      "Box<int, long>::R v;",
      "int v;",
      pre="template <class... Ts> struct Box { using R = Ts...[0]; }; Box<int, long> keep;",
      std="c++26",
      note="§4.3 TypeView `PackIndexing.selected`: resolved pack indexing is sugar.")

# Decltype (sugar) & DependentDecltype
equal("TypeView", "Decltype.expr", "decltype(1) v;", "decltype(2) v;",
      note="§4.3 TypeView `Decltype.expr`: non-dependent decltype expression is sugar.")
equal("TypeView", "Decltype.underlying", "decltype(1) v;", "int v;",
      note="§4.3 TypeView `Decltype.underlying`: non-dependent decltype is sugar.")
differ("TypeView", "DependentDecltype",
       "template <class T> struct S { decltype(T()) m; };",
       "template <class T> struct S { T m; };",
       ["changed S::m"],
       note="§4.3 TypeView `DependentDecltype`.")
differ("TypeView", "DependentDecltype.0",
       "template <class T> struct S { decltype(T()) m; };",
       "template <class T> struct S { decltype(T() + 1) m; };",
       ["changed S::m"],
       note="§4.3 TypeView `DependentDecltype.0`.")

# TypeOf
differ("TypeView", "TypeOf",
       "template <class T> struct S { T x; __typeof__(x) m; };",
       "template <class T> struct S { T x; T m; };",
       ["changed S::m"],
       note="§4.3 TypeView `TypeOf`.")
differ("TypeView", "TypeOf.operand",
       "template <class T> struct S { T x; __typeof__(x) m; };",
       "template <class T> struct S { T x; __typeof__(x + 1) m; };",
       ["changed S::m"],
       note="§4.3 TypeView `TypeOf.operand`.")
equal("TypeView", "TypeOf.underlying",
      "__typeof__(1) v;",
      "int v;",
      note="§4.3 TypeView `TypeOf.underlying`: non-dependent typeof is sugar.")
differ("TypeView", "TypeOf.unqual",
       "template <class T> struct S { T x; __typeof__(x) m; };",
       "template <class T> struct S { T x; __typeof_unqual__(x) m; };",
       ["changed S::m"],
       note="§4.3 TypeView `TypeOf.unqual`: typeof against typeof_unqual.")

# UnaryTransform
differ("TypeView", "UnaryTransform",
       "template <class T> struct S { __remove_cv(T) m; };",
       "template <class T> struct S { T m; };",
       ["changed S::m"],
       note="§4.3 TypeView `UnaryTransform`.")
differ("TypeView", "UnaryTransform.kind",
       "template <class T> struct S { __remove_cv(T) m; };",
       "template <class T> struct S { __remove_const(T) m; };",
       ["changed S::m"],
       note="§4.3 TypeView `UnaryTransform.kind`.")
differ("TypeView", "UnaryTransform.base",
       "template <class T, class U> struct S { __remove_cv(T) m; };",
       "template <class T, class U> struct S { __remove_cv(U) m; };",
       ["changed S::m"],
       note="§4.3 TypeView `UnaryTransform.base`.")
equal("TypeView", "UnaryTransform.result",
      "__remove_cv(const int) v;",
      "int v;",
      note="§4.3 TypeView `UnaryTransform.result`: non-dependent transform is sugar.")

# Auto
differ("TypeView", "Auto",
       "template <class T> auto f(T);",
       "template <class T> int f(T);",
       ["added template <class> int f(type-parameter-0-0)",
        "removed template <class> auto f(type-parameter-0-0)"],
       note="§4.3 TypeView `Auto`: undeduced auto return type against int.")
differ("TypeView", "Auto.keyword",
       "template <class T> auto f(T);",
       "template <class T> decltype(auto) f(T);",
       ["added template <class> decltype(auto) f(type-parameter-0-0)",
        "removed template <class> auto f(type-parameter-0-0)"],
       note="§4.3 TypeView `Auto.keyword`: auto against decltype(auto).")
differ("TypeView", "Auto.concept",
       "template <class T> C1 auto f(T);",
       "template <class T> C2 auto f(T);",
       ["added template <class> C2 auto f(type-parameter-0-0)",
        "removed template <class> C1 auto f(type-parameter-0-0)"],
       pre="template <class T> concept C1 = true; template <class T> concept C2 = true;",
       note="§4.3 TypeView `Auto.concept`: C1 auto against C2 auto.")
differ("TypeView", "Auto.args",
       "template <class T> C<int> auto f(T);",
       "template <class T> C<long> auto f(T);",
       ["added template <class> C<long> auto f(type-parameter-0-0)",
        "removed template <class> C<int> auto f(type-parameter-0-0)"],
       pre="template <class T, class U> concept C = true;",
       note="§4.3 TypeView `Auto.args`: C<int> auto against C<long> auto.")

# DeducedTemplateSpecialization (undeduced CTAD placeholder in C++20 NTTP)
differ("TypeView", "DeducedTemplateSpecialization",
       "template <A V> struct S {};",
       "template <int V> struct S {};",
       ["added S", "removed S"],
       pre="template <class T> struct A { T x; };",
       note="§4.3 TypeView `DeducedTemplateSpecialization`: CTAD NTTP placeholder against int.")
differ("TypeView", "DeducedTemplateSpecialization.name",
       "template <A V> struct S {};",
       "template <K V> struct S {};",
       ["added S", "removed S"],
       pre="template <class T> struct A { T x; }; template <class T> struct K { T x; };",
       note="§4.3 TypeView `DeducedTemplateSpecialization.name`: A against K.")
equal("TypeView", "DeducedTemplateSpecialization.deduced",
      "A v(1);",
      "A<int> v(1);",
      pre="template <class T> struct A { A(T); };",
      note="§4.3 TypeView `DeducedTemplateSpecialization.deduced`: deduced CTAD is sugar.")

# Attributed sugar
equal("TypeView", "Attributed.kind", "int *_Nonnull v;", "int *_Nullable v;",
      note="§4.3 TypeView `Attributed.kind`: nullability kinds are sugar.")
equal("TypeView", "Attributed.modified", "P _Nonnull v;", "int *_Nonnull v;",
      pre="using P = int *;",
      note="§4.3 TypeView `Attributed.modified`: modified type under attribute is sugar.")
equal("TypeView", "Attributed.equivalent", "int *_Nonnull v;", "int *v;",
      note="§4.3 TypeView `Attributed.equivalent`: equivalent canonical type.")

# Decayed sugar (function pointer parameter avoids ParamData.original_ty)
equal("TypeView", "Decayed", "void (*v)(int[4]);", "void (*v)(int *);",
      note="§4.3 TypeView `Decayed`: decayed parameter array type in function pointer is sugar.")
equal("TypeView", "Decayed.original", "void (*v)(int[4]);", "void (*v)(int[8]);",
      note="§4.3 TypeView `Decayed.original`: two array bounds decaying to int*.")
equal("TypeView", "Decayed.adjusted", "void (*v)(int[4]);", "void (*v)(int *);",
      note="§4.3 TypeView `Decayed.adjusted`: adjusted pointer type.")

# Splice (C++26 -freflection, unsupported)
indet("TypeView", "Splice",
      "template <auto R> struct S { typename [: R :] m; };",
      ["indeterminate S::m", "indeterminate S::m::<operands>"],
      std="c++26", args="-freflection",
      note="§4.3 TypeView `Splice`: reflection splice type is unsupported.")
indet("TypeView", "Splice.operand",
      "template <auto R> struct S { typename [: R :] m; };",
      ["indeterminate S::m", "indeterminate S::m::<operands>"],
      std="c++26", args="-freflection",
      note="§4.3 TypeView `Splice.operand`: reflection splice operand is unsupported.")

# ===========================================================================
# §4.5 Function types (FuncInfo, FuncProto, ExcSpec)
# ===========================================================================
differ("FuncInfo", "0-regparm",
       "void (__attribute__((regparm(2))) *v)(int, int);",
       "void (__attribute__((regparm(1))) *v)(int, int);",
       note="§4.5 FuncInfo `0-regparm`: regparm(2) against regparm(1).")
differ("FuncInfo", "0-sme",
       "void (*v)() __arm_streaming;",
       "void (*v)();",
       target="aarch64-unknown-linux-gnu",
       note="§4.5 FuncInfo `0-sme`: __arm_streaming against plain on AArch64.")
differ("FuncProto", "abis",
       "__attribute__((swiftcall)) void f(void **a, void **c __attribute__((swift_context)));",
       "__attribute__((swiftcall)) void f(void **a, void **c);",
       ["changed f(void **, void **)"],
       note="§4.5 FuncProto `abis`: swift_context parameter ABI against ordinary.")
differ("ExcSpec", "Dynamic",
       "void g() throw(int);",
       "void g();",
       ["changed g()"],
       std="c++17", args="-Wno-dynamic-exception-spec",
       note="§4.5 ExcSpec `Dynamic`: throw(int) against no exception specification.")
differ("ExcSpec", "Dynamic.0",
       "void g() throw(int);",
       "void g() throw(long);",
       ["changed g()"],
       std="c++17", args="-Wno-dynamic-exception-spec",
       note="§4.5 ExcSpec `Dynamic.0`: throw(int) against throw(long).")

# ===========================================================================
# §4.6 Nns
# ===========================================================================
differ("Nns", "Global",
       "template <class T> void f(T t) { ::h(t); }",
       "template <class T> void f(T t) { n::h(t); }",
       ["changed template <class> void f(type-parameter-0-0)"],
       pre="template <class T> void h(T); namespace n { template <class T> void h(T); }",
       note="§4.6 Nns `Global`: global qualifier against namespace qualifier.")
differ("Nns", "Namespace",
       "template <class T> void f(T t) { n::h(t); }",
       "template <class T> void f(T t) { ::h(t); }",
       ["changed template <class> void f(type-parameter-0-0)"],
       pre="template <class T> void h(T); namespace n { template <class T> void h(T); }",
       note="§4.6 Nns `Namespace`: namespace qualifier against global.")
equal("Nns", "Namespace.prefix",
      "namespace o { template <class T> void f(T t) { n::h(t); } }",
      "namespace o { template <class T> void f(T t) { ::o::n::h(t); } }",
      pre="namespace o { namespace n { template <class T> void h(T); } }",
      note="§4.6 Nns `Namespace.prefix`: canonical Namespace drops prefix.")
differ("Nns", "Namespace.ns",
       "template <class T> void f(T t) { a::h(t); }",
       "template <class T> void f(T t) { b::h(t); }",
       ["changed template <class> void f(type-parameter-0-0)"],
       pre="namespace a { template <class T> void h(T); } namespace b { template <class T> void h(T); }",
       note="§4.6 Nns `Namespace.ns`: namespace a against namespace b.")
equal("Nns", "NamespaceAlias",
      "template <class T> void f(T t) { al::h(t); }",
      "template <class T> void f(T t) { a::h(t); }",
      pre="namespace a { template <class T> void h(T); } namespace al = a;",
      note="§4.6 Nns `NamespaceAlias`: namespace alias against namespace.")
equal("Nns", "NamespaceAlias.prefix",
      "namespace o { template <class T> void f(T t) { al::h(t); } }",
      "namespace o { template <class T> void f(T t) { ::o::al::h(t); } }",
      pre="namespace o { namespace a { template <class T> void h(T); } namespace al = a; }",
      note="§4.6 Nns `NamespaceAlias.prefix`: prefix on namespace alias is sugar.")
equal("Nns", "NamespaceAlias.alias",
      "template <class T> void f(T t) { al1::h(t); }",
      "template <class T> void f(T t) { al2::h(t); }",
      pre="namespace a { template <class T> void h(T); } namespace al1 = a; namespace al2 = a;",
      note="§4.6 Nns `NamespaceAlias.alias`: two aliases for the same namespace.")
differ("Nns", "NamespaceAlias.ns",
       "template <class T> void f(T t) { al1::h(t); }",
       "template <class T> void f(T t) { al2::h(t); }",
       ["changed template <class> void f(type-parameter-0-0)"],
       pre="namespace a { template <class T> void h(T); } namespace b { template <class T> void h(T); } namespace al1 = a; namespace al2 = b;",
       note="§4.6 Nns `NamespaceAlias.ns`: aliases naming different namespaces.")
differ("Nns", "Type",
       "template <class T> struct S { typename T::x m; };",
       "template <class T> struct S { typename T::a::x m; };",
       ["changed S::m"],
       note="§4.6 Nns `Type`: type qualifier against identifier qualifier.")
differ("Nns", "Type.ty",
       "template <class T, class U> struct S { typename T::x m; };",
       "template <class T, class U> struct S { typename U::x m; };",
       ["changed S::m"],
       note="§4.6 Nns `Type.ty`: T:: against U::.")
equal("Nns", "Type.template_kw",
      "template <class T> struct S { typename n::template A<T>::x m; };",
      "template <class T> struct S { typename n::A<T>::x m; };",
      pre="namespace n { template <class T> struct A { using x = int; }; }",
      note="§4.6 Nns `Type.template_kw`: optional template keyword in qualifier is sugar.")
differ("Nns", "Identifier",
       "template <class T> struct S { typename T::a::x m; };",
       "template <class T> struct S { typename T::x m; };",
       ["changed S::m"],
       note="§4.6 Nns `Identifier`: identifier qualifier against type qualifier.")
differ("Nns", "Identifier.prefix",
       "template <class T, class U> struct S { typename T::a::x m; };",
       "template <class T, class U> struct S { typename U::a::x m; };",
       ["changed S::m"],
       note="§4.6 Nns `Identifier.prefix`: T::a:: against U::a::.")
differ("Nns", "Identifier.name",
       "template <class T> struct S { typename T::a::x m; };",
       "template <class T> struct S { typename T::b::x m; };",
       ["changed S::m"],
       note="§4.6 Nns `Identifier.name`: T::a:: against T::b::.")
indet("Nns", "Splice",
      "template <auto R> struct S { typename [: R :]::x m; };",
      ["indeterminate S::m", "indeterminate S::m::<operands>"],
      std="c++26", args="-freflection",
      note="§4.6 Nns `Splice`: reflection splice qualifier is unsupported.")
indet("Nns", "Splice.0",
      "template <auto R> struct S { typename [: R :]::x m; };",
      ["indeterminate S::m", "indeterminate S::m::<operands>"],
      std="c++26", args="-freflection",
      note="§4.6 Nns `Splice.0`: reflection splice qualifier operand is unsupported.")

# ===========================================================================
# §4.6 TemplateName
# ===========================================================================
differ("TemplateName", "Template",
       "template <template <class> class P, class T> struct S { A<T> m; };",
       "template <template <class> class P, class T> struct S { P<T> m; };",
       ["changed S::m"],
       pre="template <class T> struct A {};",
       note="§4.6 TemplateName `Template`: named template against template template parameter.")
differ("TemplateName", "Template.0",
       "template <class T> struct S { A<T> m; };",
       "template <class T> struct S { K<T> m; };",
       ["changed S::m"],
       pre="template <class T> struct A {}; template <class T> struct K {};",
       note="§4.6 TemplateName `Template.0`: A against K.")

equal("TemplateName", "Qualified",
      "namespace n { template <class T> struct S { n::A<T> m; }; }",
      "namespace n { template <class T> struct S { A<T> m; }; }",
      pre="namespace n { template <class T> struct A {}; }",
      note="§4.6 TemplateName `Qualified`: qualified template name against unqualified.")
equal("TemplateName", "Qualified.nns",
      "namespace o { template <class T> struct S { n::A<T> m; }; }",
      "namespace o { template <class T> struct S { ::o::n::A<T> m; }; }",
      pre="namespace o { namespace n { template <class T> struct A {}; } }",
      note="§4.6 TemplateName `Qualified.nns`: two qualifiers naming the same template.")
equal("TemplateName", "Qualified.template_kw",
      "template <class T> struct S { n::template A<T> m; };",
      "template <class T> struct S { n::A<T> m; };",
      pre="namespace n { template <class T> struct A {}; }",
      note="§4.6 TemplateName `Qualified.template_kw`: optional template keyword is sugar.")
equal("TemplateName", "Qualified.underlying",
      "template <class T> struct S { n::A<T> m; };",
      "template <class T> struct S { A<T> m; };",
      pre="namespace n { template <class T> struct A {}; } using n::A;",
      note="§4.6 TemplateName `Qualified.underlying`: qualified against using-declared.")

differ("TemplateName", "DependentIdentifier",
       "template <class T, template <class> class P> struct S { O<T::template X> m; };",
       "template <class T, template <class> class P> struct S { O<P> m; };",
       ["changed S::m"],
       pre="template <template <class> class P> struct O {};",
       note="§4.6 TemplateName `DependentIdentifier`: dependent template argument against ttp.")
differ("TemplateName", "DependentIdentifier.nns",
       "template <class T, class U> struct S { O<T::template X> m; };",
       "template <class T, class U> struct S { O<U::template X> m; };",
       ["changed S::m"],
       pre="template <template <class> class P> struct O {};",
       note="§4.6 TemplateName `DependentIdentifier.nns`: T::template X against U::template X.")
differ("TemplateName", "DependentIdentifier.name",
       "template <class T> struct S { O<T::template X> m; };",
       "template <class T> struct S { O<T::template Y> m; };",
       ["changed S::m"],
       pre="template <template <class> class P> struct O {};",
       note="§4.6 TemplateName `DependentIdentifier.name`: T::template X against T::template Y.")

# TemplateTemplateParm (sugar)
equal("TemplateName", "TemplateTemplateParm",
      "template <template <class> class P, class T> struct S { P<T> m; };",
      "template <template <class> class Q, class T> struct S { Q<T> m; };",
      note="§4.6 TemplateName `TemplateTemplateParm`: rename is sugar.")
equal("TemplateName", "TemplateTemplateParm.decl",
      "template <template <class> class P> struct S { O<P> m; };",
      "template <template <class> class Q> struct S { O<Q> m; };",
      pre="template <template <class> class X> struct O {};",
      note="§4.6 TemplateName `TemplateTemplateParm.decl`: parameter decl is sugar.")
equal("TemplateName", "TemplateTemplateParm.depth",
      "template <template <class> class P> struct O { template <class T> struct S { P<T> m; }; };",
      "template <template <class> class Q> struct O { template <class T> struct S { Q<T> m; }; };",
      note="§4.6 TemplateName `TemplateTemplateParm.depth`: sugar copy of depth.")
equal("TemplateName", "TemplateTemplateParm.index",
      "template <class A, template <class> class P> struct S { P<A> m; };",
      "template <class A, template <class> class Q> struct S { Q<A> m; };",
      note="§4.6 TemplateName `TemplateTemplateParm.index`: sugar copy of index.")
equal("TemplateName", "TemplateTemplateParm.pack",
      "template <template <class> class... Ps> struct S { O<Ps...> m; };",
      "template <template <class> class... Qs> struct S { O<Qs...> m; };",
      pre="template <template <class> class... X> struct O {};",
      note="§4.6 TemplateName `TemplateTemplateParm.pack`: sugar copy of pack.")

# CanonTemplateTemplateParm
differ("TemplateName", "CanonTemplateTemplateParm",
       "template <template <class> class P, class T> struct S { P<T> m; };",
       "template <template <class> class P, class T> struct S { A<T> m; };",
       ["changed S::m"],
       pre="template <class T> struct A {};",
       note="§4.6 TemplateName `CanonTemplateTemplateParm`.")
differ("TemplateName", "CanonTemplateTemplateParm.depth",
       "template <template <class> class P> struct O { template <template <class> class Q, class T> struct S { P<T> m; }; };",
       "template <template <class> class P> struct O { template <template <class> class Q, class T> struct S { Q<T> m; }; };",
       ["changed O::S::m"],
       note="§4.6 TemplateName `CanonTemplateTemplateParm.depth`: depth 0 against depth 1.")
differ("TemplateName", "CanonTemplateTemplateParm.index",
       "template <template <class> class P, template <class> class Q, class T> struct S { P<T> m; };",
       "template <template <class> class P, template <class> class Q, class T> struct S { Q<T> m; };",
       ["changed S::m"],
       note="§4.6 TemplateName `CanonTemplateTemplateParm.index`: index 0 against index 1.")
differ("TemplateName", "CanonTemplateTemplateParm.pack",
       "template <class... Us> struct O { template <template <class> class P> struct S { void (*m)(P<Us>...); }; };",
       "template <class... Us> struct O { template <template <class> class... P> struct S { void (*m)(P<Us>...); }; };",
       ["changed O", "added O::S", "added O::S::m", "removed O::S", "removed O::S::m"],
       note="§4.6 TemplateName `CanonTemplateTemplateParm.pack`: non-pack against pack inside same PackExpansion.")

# SubstTemplateTemplateParm (sugar)
equal("TemplateName", "SubstTemplateTemplateParm",
      "W<A>::R v;",
      "A<int> v;",
      pre="template <class T> struct A {}; template <template <class> class P> struct W { using R = P<int>; }; W<A> keep;",
      note="§4.6 TemplateName `SubstTemplateTemplateParm`: sugar.")
equal("TemplateName", "SubstTemplateTemplateParm.replacement",
      "W<n::A>::R v;",
      "W<A>::R v;",
      pre="namespace n { template <class T> struct A {}; } using n::A; template <template <class> class P> struct W { using R = P<int>; };",
      note="§4.6 TemplateName `SubstTemplateTemplateParm.replacement`: sugar.")
equal("TemplateName", "SubstTemplateTemplateParm.associated",
      "W1<A>::R v;",
      "W2<A>::R v;",
      pre="template <class T> struct A {}; template <template <class> class P> struct W1 { using R = P<int>; }; template <template <class> class P> struct W2 { using R = P<int>; }; W1<A> k1; W2<A> k2;",
      note="§4.6 TemplateName `SubstTemplateTemplateParm.associated`: sugar.")
equal("TemplateName", "SubstTemplateTemplateParm.index",
      "W<A, A>::R1 v;",
      "W<A, A>::R2 v;",
      pre="template <class T> struct A {}; template <template <class> class P, template <class> class Q> struct W { using R1 = P<int>; using R2 = Q<int>; };",
      note="§4.6 TemplateName `SubstTemplateTemplateParm.index`: sugar.")

# SubstTemplateTemplateParmPack
SUBST_TTP_PRE = (
    "template <class T> struct A {};\n"
    "template <class T> struct K {};\n"
    "template <class T> struct C {};\n"
    "template <template <class> class... Ps> struct S1 { template <class... Us> void f(Ps<Us>...); };\n"
    "template <template <class> class... Ps> struct S2 { template <class... Us> void f(Ps<Us>...); };"
)
differ("TemplateName", "SubstTemplateTemplateParmPack",
       "template <template <class> class... Ps> struct S { template <class... Us> void f(Ps<Us>...); };\ntemplate struct S<A, K>;",
       "template <template <class> class... Ps> struct S { template <class... Us> void f(A<Us>...); };\ntemplate struct S<A, K>;",
       ["changed S",
        "changed S<A, K>",
        "removed template <class...> void S::f(template-parameter-0-0<type-parameter-1-0>...)",
        "added template <class...> void S::f(A<type-parameter-1-0>...)",
        "removed template <class...> void S<A, K>::f(Ps<type-parameter-0-0>...)",
        "added template <class...> void S<A, K>::f(A<type-parameter-0-0>...)"],
       pre="template <class T> struct A {}; template <class T> struct K {};",
       note="§4.6 TemplateName `SubstTemplateTemplateParmPack`.")
differ("TemplateName", "SubstTemplateTemplateParmPack.associated",
       "template <template <class> class... Ps> struct Outer { template <template <class> class... Qs> struct Inner { template <class... Ds> void f(Ps<Ds>...); }; };\nOuter<A, K>::Inner<A, K> keep;",
       "template <template <class> class... Ps> struct Outer { template <template <class> class... Qs> struct Inner { template <class... Ds> void f(Qs<Ds>...); }; };\nOuter<A, K>::Inner<A, K> keep;",
       ["added template <class...> void Outer::Inner::f(template-parameter-1-0<type-parameter-2-0>...)",
        "derived-added template <class...> void Outer<A, K>::Inner<A, K>::f(Qs<type-parameter-0-0>...)",
        "changed Outer::Inner",
        "removed template <class...> void Outer::Inner::f(template-parameter-0-0<type-parameter-2-0>...)",
        "derived-removed template <class...> void Outer<A, K>::Inner<A, K>::f(Ps<type-parameter-0-0>...)"],
       pre="template <class T> struct A {}; template <class T> struct K {};",
       note="§4.6 TemplateName `SubstTemplateTemplateParmPack.associated`: isolated Outer against Inner in Outer<A, K>::Inner<A, K>::f.")
differ("TemplateName", "SubstTemplateTemplateParmPack.index",
       "template <template <class> class... As, template <class> class... Bs> struct H<L<As...>, L<Bs...>> { template <class... Cs> void f(As<Cs>...); };\ntemplate struct H<L<A, K>, L<A, K>>;",
       "template <template <class> class... As, template <class> class... Bs> struct H<L<As...>, L<Bs...>> { template <class... Cs> void f(Bs<Cs>...); };\ntemplate struct H<L<A, K>, L<A, K>>;",
       ["added template <class...> void H<L<A, K>, L<A, K>>::f(type-parameter-1<type-parameter-0-0>...)",
        "added template <class...> void H<L<template-parameter-0-0...>, L<template-parameter-0-1...>>::f(template-parameter-0-1<type-parameter-1-0>...)",
        "changed H<L<A, K>, L<A, K>>",
        "changed H<L<template-parameter-0-0...>, L<template-parameter-0-1...>>",
        "removed template <class...> void H<L<A, K>, L<A, K>>::f(type-parameter-0<type-parameter-0-0>...)",
        "removed template <class...> void H<L<template-parameter-0-0...>, L<template-parameter-0-1...>>::f(template-parameter-0-0<type-parameter-1-0>...)"],
       pre="template <class T> struct A {}; template <class T> struct K {}; template <template <class> class... Ts> struct L {}; template <class X, class Y> struct H;",
       note="§4.6 TemplateName `SubstTemplateTemplateParmPack.index`: index 0 against index 1.")
differ("TemplateName", "SubstTemplateTemplateParmPack.args",
       "template struct S1<A, K>;",
       "template struct S1<A, C>;",
       ["added S1<A, C>",
        "added template <class...> void S1<A, C>::f(Ps<type-parameter-0-0>...)",
        "removed S1<A, K>",
        "removed template <class...> void S1<A, K>::f(Ps<type-parameter-0-0>...)"],
       pre=SUBST_TTP_PRE,
       note="§4.6 TemplateName `SubstTemplateTemplateParmPack.args`: <A, K> against <A, C>.")

# Using template name (sugar)
equal("TemplateName", "Using",
      "template <class T> struct S { A<T> m; };",
      "template <class T> struct S { n::A<T> m; };",
      pre="namespace n { template <class T> struct A {}; } using n::A;",
      note="§4.6 TemplateName `Using`: using-declared template against qualified.")
equal("TemplateName", "Using.shadow",
      "template <class T> struct S { A<T> m; };",
      "template <class T> struct S { b::A<T> m; };",
      pre="namespace n { template <class T> struct A {}; } namespace b { using n::A; } using n::A;",
      note="§4.6 TemplateName `Using.shadow`: two using-shadows for one template.")
equal("TemplateName", "Using.underlying",
      "template <class T> struct S { A<T> m; };",
      "template <class T> struct S { n::A<T> m; };",
      pre="namespace n { template <class T> struct A {}; } using n::A;",
      note="§4.6 TemplateName `Using.underlying`: sugar.")

# SpliceProfile (C++26 -freflection, unsupported)
indet("TemplateName", "SpliceProfile",
      "template <auto R> struct S { typename [: R :]<int> m; };",
      ["indeterminate S::m", "indeterminate S::m::<operands>"],
      std="c++26", args="-freflection",
      note="§4.6 TemplateName `SpliceProfile`: reflection template splice is unsupported.")
indet("TemplateName", "SpliceProfile.0",
      "template <auto R> struct S { typename [: R :]<int> m; };",
      ["indeterminate S::m", "indeterminate S::m::<operands>"],
      std="c++26", args="-freflection",
      note="§4.6 TemplateName `SpliceProfile.0`: reflection template splice profile is unsupported.")

# ===========================================================================
# §4.6 ArgView
# ===========================================================================
ARG_PRE = (
    "template <int N, class T> int g(T);\n"
    "template <class U, class T> int g(T);\n"
    "template <template <class> class P, class T> int g(T);\n"
    "template <class T> struct A {};\n"
    "template <class T> struct K {};"
)
differ("ArgView", "Type",
       "template <class T> int f(T t) { return g<int>(t); }",
       "template <class T> int f(T t) { return g<sizeof(T)>(t); }",
       ["changed template <class> int f(type-parameter-0-0)"],
       pre=ARG_PRE,
       note="§4.6 ArgView `Type`: type argument against profile argument.")
differ("ArgView", "Type.0",
       "template <class T> struct S { X<T, int> m; };",
       "template <class T> struct S { X<T, long> m; };",
       ["changed S::m"],
       pre="template <class T, class U> struct X {};",
       note="§4.6 ArgView `Type.0`: int against long.")
differ("ArgView", "Template",
       "template <class T> int f(T t) { return g<A>(t); }",
       "template <class T> int f(T t) { return g<int>(t); }",
       ["changed template <class> int f(type-parameter-0-0)"],
       pre=ARG_PRE,
       note="§4.6 ArgView `Template`: template argument against type argument.")
differ("ArgView", "Template.0",
       "template <class T> struct S { X<A, T> m; };",
       "template <class T> struct S { X<K, T> m; };",
       ["changed S::m"],
       pre="template <class T> struct A {}; template <class T> struct K {}; template <template <class> class P, class T> struct X {};",
       note="§4.6 ArgView `Template.0`: A against K.")
differ("ArgView", "TemplateExpansion",
       "template <template <class> class P, template <class> class... Ps> struct S { X<Ps...> m; };",
       "template <template <class> class P, template <class> class... Ps> struct S { X<P> m; };",
       ["changed S::m"],
       pre="template <template <class> class... Ps> struct X {};",
       note="§4.6 ArgView `TemplateExpansion`: pack expansion against single template.")
differ("ArgView", "TemplateExpansion.name",
       "template <template <class> class... Ps> struct O { template <template <class> class... Qs> struct S { X<Ps...> m; }; };",
       "template <template <class> class... Ps> struct O { template <template <class> class... Qs> struct S { X<Qs...> m; }; };",
       ["changed O::S::m"],
       pre="template <template <class> class... Ps> struct X {};",
       note="§4.6 ArgView `TemplateExpansion.name`: Ps... against Qs....")
differ("ArgView", "Profile",
       "template <class T> int f(T t) { return g<sizeof(T)>(t); }",
       "template <class T> int f(T t) { return g<int>(t); }",
       ["changed template <class> int f(type-parameter-0-0)"],
       pre=ARG_PRE,
       note="§4.6 ArgView `Profile`: dependent expression profile against type.")
differ("ArgView", "Profile.0",
       "template <class T> struct S { X<sizeof(T)> m; };",
       "template <class T> struct S { X<sizeof(T) + 1> m; };",
       ["changed S::m"],
       pre="template <unsigned long N> struct X {};",
       note="§4.6 ArgView `Profile.0`: sizeof(T) against sizeof(T) + 1.")
differ("ArgView", "Pack",
       "template <class... Ts> struct X {};\ntemplate struct X<int>;",
       "template <class T> struct X {};\ntemplate struct X<int>;",
       ["added X", "added X<int>", "removed X", "removed X<int>"],
       note="§4.6 ArgView `Pack`: pack of one element <int> against non-pack <int>.")
differ("ArgView", "Pack.0",
       "template struct S1<int, long>;",
       "template struct S1<int, double>;",
       ["added S1<int, double>",
        "added template <class...> void S1<int, double>::f(Pair<Ts, type-parameter-0-0>...)",
        "removed S1<int, long>",
        "removed template <class...> void S1<int, long>::f(Pair<Ts, type-parameter-0-0>...)"],
       pre=SUBST_PACK_PRE,
       note="§4.6 ArgView `Pack.0`: pack elements <int, long> against <int, double>.")


# ===========================================================================
# Extra pairs for WP-106 Items 1-5 & 7 (under `_/<slug>/`)
# ===========================================================================

# --- Item 1: §4.2 rules (both equal AND differ pairs) ---
equal("_", "type-r1-first-spelling-equal",
      "template <int N> struct A { int a[N + 1]; }; template <int M> struct K { int a[M + 1]; };",
      "template <int X> struct A { int a[X + 1]; }; template <int Y> struct K { int a[Y + 1]; };",
      note="WP-106 item 1 (§4.2 rule 1): same profile spelled with different param names is equal.")
differ("_", "type-r1-first-spelling-differ",
       "template <int N> struct A { int a[N + 1]; };",
       "template <int N> struct A { int a[1 + N]; };",
       ["changed A::a"],
       note="WP-106 item 1 (§4.2 rule 1): N + 1 against 1 + N are distinct profiles.")

equal("_", "type-r2-alias-chain-equal",
      "Box<int>::R v;",
      "int v;",
      pre="template <class T> struct Box { template <class U> using A = U; template <class U> using K = U; using R = A<K<T>>; }; Box<int> keep;",
      note="WP-106 item 1 (§4.2 rule 2): nested alias templates naming int equal int.")
differ("_", "type-r2-alias-result-differ",
       "Ptr<int> v;",
       "Ptr<long> v;",
       pre="template <class T> using Ptr = T *;",
       note="WP-106 item 1 (§4.2 rule 2): alias template naming different types differs.")
differ("_", "type-r2-void-t-found-set-differ",
       "int h(int); template <class T> void f(void_t<decltype(h(T()))>*);",
       "int h(int); long h(long); template <class T> void f(void_t<decltype(h(T()))>*);",
       ["added h(long)", "changed template <class> void f(void *)"],
       pre="template <class T> using void_t = void;",
       note="WP-106 item 1 (§4.2 rule 2): void_t<decltype(h(T()))> records h's found set via own_spelling rule 4.")

equal("_", "type-r3-exc-spec-normal-equal",
      "void (*v)() noexcept(true);",
      "void (*v)() noexcept;",
      note="WP-106 item 1 (§4.2 rule 3): noexcept(true) normalises to Nothrow.")
equal("_", "type-r3-exc-spec-fn-decl-equal",
      "void f() noexcept(true);",
      "void f() noexcept;",
      note="WP-106 item 1 (§4.2 rule 3): function declaration noexcept(true) equals noexcept.")
equal("_", "type-r3-exc-spec-false-equal",
      "void f() noexcept(false);",
      "void f();",
      note="WP-106 item 1 (§4.2 rule 3): noexcept(false) normalises to None.")
differ("_", "type-r3-exc-spec-normal-differ",
       "void (*v)() noexcept(true);",
       "void (*v)() noexcept(false);",
       note="WP-106 item 1 (§4.2 rule 3): noexcept(true) against noexcept(false) differ.")

equal("_", "type-r5-cc-default-equal",
      "void (__attribute__((sysv_abi)) *v)();",
      "void (*v)();",
      note="WP-106 item 1 (§4.2 rule 5): sysv_abi is default on x86-64 Linux -> equal.")
differ("_", "type-r5-cc-nondefault-differ",
       "void (__attribute__((ms_abi)) *v)();",
       "void (*v)();",
       note="WP-106 item 1 (§4.2 rule 5): ms_abi differs from default.")

equal("_", "type-r6-trailing-return-equal",
      "auto f(int) -> int;",
      "int f(int);",
      note="WP-106 item 1 (§4.2 rule 6): trailing return type is spelling.")
differ("_", "type-r6-trailing-return-differ",
       "auto f(int) -> int;",
       "auto f(int) -> long;",
       ["changed f(int)"],
       note="WP-106 item 1 (§4.2 rule 6): trailing return type int against long differs.")

differ("_", "type-r7-decltype-paren-nondep",
       "decltype(x) v = x;",
       "decltype((x)) v = x;",
       pre="int x = 0;",
       note="WP-106 item 1 (§4.2 rule 7): decltype(x) is int, decltype((x)) is int&.")
differ("_", "type-r7-decltype-paren-dep",
       "template <class T> struct S { T x; decltype(x) f(); };",
       "template <class T> struct S { T x; decltype((x)) f(); };",
       ["changed S::f()"],
       note="WP-106 item 1 (§4.2 rule 7): DependentDecltype keeps ParenExpr in profile mode.")

equal("_", "type-sugar-typedef-chain-equal",
      "C v;",
      "int v;",
      pre="typedef int A; using K = A; typedef K C;",
      note="WP-106 item 1: typedef/alias chain is sugar.")
differ("_", "type-attr-noreturn-differ",
       "void (*v)() __attribute__((noreturn));",
       "void (*v)();",
       note="WP-106 item 1: GNU noreturn changes FuncInfo.noreturn so types differ.")

# --- Item 2: Dependent types by structure ---
equal("_", "type-dep-keyword-none-vs-typename",
      "template <class T> struct S { using R = typename T::x; };",
      "template <class T> struct S { using R = T::x; };",
      note="WP-106 item 2: C++20 down-with-typename canonicalises None to Typename.")
equal("_", "type-dep-keyword-struct-vs-class",
      "template <class T> struct S { struct T::x m; };",
      "template <class T> struct S { class T::x m; };",
      note="WP-106 item 2: struct and class in DependentName canonicalise alike (as Struct).")
differ("_", "type-dep-keyword-struct-vs-union",
       "template <class T> struct S { struct T::x m; };",
       "template <class T> struct S { union T::x m; };",
       ["changed S::m"],
       note="WP-106 item 2: struct against union in DependentName differs.")
differ("_", "type-dep-ttp-specialisation",
       "template <template <class> class P> struct S { P<int> m; };",
       "template <template <class> class P> struct S { P<long> m; };",
       ["changed S::m"],
       note="WP-106 item 2: P<int> against P<long> on a template template parameter.")
differ("_", "type-dep-pack-indexing-dep-index",
       "template <int I, class... Ts> struct S { Ts...[I] m; };",
       "template <int I, class... Ts> struct S { Ts...[I + 1] m; };",
       ["changed S::m"],
       std="c++26",
       note="WP-106 item 2: pack indexing with dependent index I against I + 1.")

# --- Item 3: Substituted forms (both directions with instantiations) ---
equal("_", "type-subst-member-fn-ptr-equal",
      "void (S<int>::*v)(int) = &S<int>::f;",
      "S<int>::M v = &S<int>::f;",
      pre="template <class T> struct S { using M = void (S::*)(T); void f(T); }; S<int> keep;",
      note="WP-106 item 3: S<int>::f(T) substituted as int equals void(S<int>::*)(int).")
equal("_", "type-subst-default-arg-equal",
      "S<int>::R v;",
      "int v;",
      pre="template <class T, class U = T> struct S { using R = U; }; S<int> keep;",
      note="WP-106 item 3: substituted default template argument equals replacement.")
differ("_", "type-subst-instantiated-twice-differ",
       "S<int>::R v;",
       "S<long>::R v;",
       pre="template <class T> struct S { using R = T; };",
       note="WP-106 item 3: class template member instantiated twice (int against long) differs.")
differ("_", "type-subst-pack-differ",
       "decltype(&Box<int, long>::f) v;",
       "decltype(&Box<int, double>::f) v;",
       pre="template <class... Ts> struct Box { static void f(Ts...); };",
       note="WP-106 item 3: substituted pack elements <int, long> against <int, double> differ.")

# --- Item 4: Qualifiers and template names ---
equal("_", "type-nns-elaborated-vs-plain",
      "n::S v;",
      "S v;",
      pre="namespace n { struct S {}; } using n::S;",
      note="WP-106 item 4: Nns in Elaborated is spelling, not written.")
equal("_", "type-nns-alias-in-dep-name",
      "template <class T> struct S { typename al::Box<T>::x m; };",
      "template <class T> struct S { typename n::Box<T>::x m; };",
      pre="namespace n { template <class T> struct Box { using x = int; }; } namespace al = n;",
      note="WP-106 item 4: namespace alias inside Nns of dependent name equals namespace.")
equal("_", "type-dep-template-kw-equal",
      "template <class T> struct S { typename n::template Box<T> m; };",
      "template <class T> struct S { typename n::Box<T> m; };",
      pre="namespace n { template <class T> struct Box {}; }",
      note="WP-106 item 4: optional template keyword on non-dependent template name is equal.")
equal("_", "type-tname-ctad-qualified-equal",
      "template <class T> auto f(T t) -> decltype(n::A(t));",
      "template <class T> auto f(T t) -> decltype(A(t));",
      pre="namespace n { template <class T> struct A { A(T); }; } using n::A;",
      note="WP-106 item 4: qualified vs using template name in CTAD profile (`write_template_name`).")

# --- Item 5: Template arguments (ArgView) ---
equal("_", "type-arg-evaluated-expr-equal",
      "X<1 + 2> v;",
      "X<3> v;",
      pre="template <int N> struct X {};",
      note="WP-106 item 5: evaluated expression argument 1+2 equals 3.")
differ("_", "type-arg-empty-pack-vs-one",
       "X<> v;",
       "X<int> v;",
       pre="template <class... Ts> struct X {};",
       note="WP-106 item 5: empty pack <> against one-element pack <int>.")
differ("_", "type-arg-nullptr-two-types",
       "X<static_cast<int *>(nullptr)> v;",
       "X<static_cast<long *>(nullptr)> v;",
       pre="template <auto P> struct X {};",
       note="WP-106 item 5: null pointer of two types (int* against long*).")
differ("_", "type-arg-decl-same-value",
       "X<&a> v;",
       "X<&b> v;",
       pre="int a = 0; int b = 0; template <int *P> struct X {};",
       note="WP-106 item 5: declaration argument &a against &b of same value.")
differ("_", "type-funcinfo-regparm-zero-vs-absent",
       "void (__attribute__((regparm(0))) *v)(int);",
       "void (*v)(int);",
       note="§4.5 FuncInfo `0-regparm`: regparm(0) against absent (n+1 vs 0).")
differ("_", "type-funcinfo-sme-two-modes",
       "void (*v)() __arm_streaming;",
       "void (*v)() __arm_streaming_compatible;",
       target="aarch64-unknown-linux-gnu",
       note="§4.5 FuncInfo `0-sme`: __arm_streaming against __arm_streaming_compatible.")
equal("_", "type-r2-void-t-nondep-equal",
      "Box<int>::R *v;",
      "Box<long>::R *v;",
      pre="template <class T> struct Box { template <class U> using void_t = void; using R = void_t<T>; }; Box<int> k1; Box<long> k2;",
      note="WP-106 item 1 (§4.2 rule 2): non-dependent void_t<int> equals void_t<long>.")
indet("_", "ctad-dependent-var",
      "template <class T> void f(T t) { A x(t); }",
      ["indeterminate template <class> void f(type-parameter-0-0)"],
      pre="template <class T> struct A { A(T); };",
      note="WP-106 defect #2 guard: dependent CTAD variable drops template name in Kiln canonicalisation -> indeterminate.")
indet("_", "typeof-unqual-dependent-type",
      "template <class T> struct S { __typeof_unqual__(T) m; };",
      ["indeterminate S::m"],
      note="WP-106 defect #3 guard: __typeof_unqual__(dependent type) drops unqual in Kiln canonicalisation -> indeterminate.")

# --- WP-106 Fix Round 1: W1, W2, W3, Must-fix, and R02-R05 pins ---
indet("_", "typeof-unqual-functional-cast",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class T> auto f(T t) -> decltype(T(t));\n"
      "template <class T> auto g(T t) -> decltype(U<T>(t));",
      ["indeterminate U",
       "indeterminate template <class> decltype(T(t)) g(type-parameter-0-0)",
       "indeterminate template <class> decltype(T(t)) g(type-parameter-0-0)::<operands>"],
      note="WP-106 FR1 (W1): functional cast U<T>(t) in decltype must be indeterminate while T(t) stays determinate.")
indet("_", "typeof-unqual-functional-cast-requires",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class T> void f(T t) requires requires { T(t); } {}\n"
      "template <class T> void g(T t) requires requires { U<T>(t); } {}",
      ["indeterminate U",
       "indeterminate template <class> void g(type-parameter-0-0) requires requires { U<T>(t); }"],
      note="WP-106 FR1 (W1): functional cast U<T>(t) in requires-clause hits expr_profile directly while T(t) stays determinate.")
indet("_", "typeof-unqual-call-args-body",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class X, class T> int h(T);\n"
      "template <class T> int f(T t) { return h<T>(t); }\n"
      "template <class T> int g(T t) { return h<U<T>>(t); }",
      ["indeterminate U",
       "indeterminate template <class> int g(type-parameter-0-0)"],
      note="WP-106 FR1 (W2): write_args unit-level branch scans h<U<T>>(t) in function template body.")
indet("_", "typeof-unqual-call-args-sig",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class X, class T> X h(T);\n"
      "template <class T> auto f(T t) -> decltype(h<T>(t));\n"
      "template <class T> auto g(T t) -> decltype(h<U<T>>(t));",
      ["indeterminate U",
       "indeterminate template <class> decltype(h<T>(t)) g(type-parameter-0-0)",
       "indeterminate template <class> decltype(h<T>(t)) g(type-parameter-0-0)::<operands>"],
      note="WP-106 FR1 (W2): decltype(h<U<T>>(t)) in signature must be indeterminate while decltype(h<T>(t)) stays determinate.")
indet("_", "typeof-unqual-partial-spec",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class A, class C> struct X {};\n"
      "template <class T> struct X<T, U<T>> {};\n"
      "template <class A, class C> struct Y {};\n"
      "template <class T> struct Y<T, T> {};",
      ["indeterminate U",
       "indeterminate X<type-parameter-0-0, type-parameter-0-0>"],
      note="WP-106 FR1 (W2): write_args key/profile branch scans partial spec X<T, U<T>> while Y<T, T> stays determinate.")
indet("_", "typeof-unqual-decltype-static-cast-f-first",
      "template <class T> auto f(T t) -> decltype(static_cast<T>(t));\n"
      "template <class T> auto g(T t) -> decltype(static_cast<__typeof_unqual__(T)>(t));",
      ["indeterminate template <class> decltype(static_cast<T>(t)) g(type-parameter-0-0)",
       "indeterminate template <class> decltype(static_cast<T>(t)) g(type-parameter-0-0)::<operands>"],
      note="WP-106 FR1 (W3): f first then g; g must be indeterminate and f must remain determinate.")
indet("_", "typeof-unqual-decltype-static-cast-g-first",
      "template <class T> auto g(T t) -> decltype(static_cast<__typeof_unqual__(T)>(t));\n"
      "template <class T> auto f(T t) -> decltype(static_cast<T>(t));",
      ["indeterminate template <class> decltype(static_cast<typeof_unqual(T)>(t)) g(type-parameter-0-0)",
       "indeterminate template <class> decltype(static_cast<typeof_unqual(T)>(t)) g(type-parameter-0-0)::<operands>",
       "indeterminate template <class> decltype(static_cast<typeof_unqual(T)>(t)) f(type-parameter-0-0)",
       "indeterminate template <class> decltype(static_cast<typeof_unqual(T)>(t)) f(type-parameter-0-0)::<operands>"],
      note="WP-106 FR2 (WA1 / Kiln WP-3736): reverse-order control (g first then f). Kiln merges both into one ProfileId whose first_expr is g's typeof_unqual, so expr_dep::profile poisons the shared profile and refuses both g and f.")
indet("_", "typeof-unqual-decltype-cstyle-cast",
      "template <class T> auto f(T t) -> decltype((T)t);\n"
      "template <class T> auto g(T t) -> decltype((__typeof_unqual__(T))t);",
      ["indeterminate template <class> decltype((T)t) g(type-parameter-0-0)",
       "indeterminate template <class> decltype((T)t) g(type-parameter-0-0)::<operands>"],
      note="WP-106 FR1 (W3): C-style cast (__typeof_unqual__(T))t in decltype must be indeterminate while (T)t stays determinate.")
indet("_", "typeof-unqual-typeof-expr-cast",
      "template <class T> auto f(T t) -> __typeof__(static_cast<T>(t));\n"
      "template <class T> auto g(T t) -> __typeof__(static_cast<__typeof_unqual__(T)>(t));",
      ["indeterminate template <class> typeof (static_cast<T>(t)) g(type-parameter-0-0)",
       "indeterminate template <class> typeof (static_cast<T>(t)) g(type-parameter-0-0)::<operands>"],
      note="WP-106 FR1 (W3): TypeOfOperand::Expr descends into cast operand.")
equal("_", "typeof-unqual-pointer-equal",
      "template <class T> struct S { __typeof_unqual__(T *) m; };",
      "template <class T> struct S { T *m; };",
      note="WP-106 FR1 (Must-fix): __typeof_unqual__(T*) cannot acquire top-level cv-qualifiers -> equal and determinate.")
indet("_", "typeof-unqual-array-element",
      "template <class T> struct S { __typeof_unqual__(T[4]) u; __typeof_unqual__(T *) p; };",
      ["indeterminate S::u"],
      note="WP-106 FR1 (Must-fix): __typeof_unqual__(T[4]) recurses into array element T -> indeterminate, while T* stays determinate.")
equal("_", "typeof-dependent-equal",
      "template <class T> struct S { __typeof__(T) m; };",
      "template <class T> struct S { T m; };",
      note="WP-106 FR1 (R02): dependent __typeof__(T) with unqual == false is equal and determinate.")
equal("_", "typeof-unqual-nondep-equal",
      "__typeof_unqual__(const int) v;",
      "int v;",
      note="WP-106 FR1 (R03): non-dependent __typeof_unqual__(const int) equals int and is determinate.")
indet("_", "typeof-unqual-template-arg",
      "template <class T> struct Box {};\n"
      "template <class T> struct S { Box<__typeof_unqual__(T)> u; Box<T> plain; };",
      ["indeterminate S::u"],
      note="WP-106 FR1 (R04): lost_sugar_cause scans template arguments of Box<__typeof_unqual__(T)>.")
indet("_", "typeof-unqual-through-sugar",
      "template <class T> struct S {\n"
      "    typedef __typeof_unqual__(T) Td;\n"
      "    struct Inner { typedef __typeof_unqual__(T) K; };\n"
      "    struct D : Inner { using Inner::K; K b; };\n"
      "    Td a;\n"
      "    __typeof_unqual__(T) x;\n"
      "    decltype(x) c;\n"
      "    T plain;\n"
      "};",
      ["indeterminate S::Td",
       "indeterminate S::Inner::K",
       "indeterminate S::D::b",
       "indeterminate S::a",
       "indeterminate S::x",
       "indeterminate S::c",
       "indeterminate S::c::<operands>"],
      note="WP-106 FR1 (R05): lost_sugar_cause scans through Typedef (S::a), Using (S::D::b), and Decltype (S::c).")

# --- WP-106 Fix Round 2: WA1, WA2, WA3, MF1, SF1-SF4 ---
# WA1 (Kiln WP-3736 / K2): DependentBitInt & ProfileId::first_expr scanning
indet("_", "typeof-unqual-bitint-sig",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class T> void g(T, _BitInt(8 + __is_same(U<T>, int)));",
      ["indeterminate U",
       "indeterminate template <class> void g(type-parameter-0-0, _BitInt(8 + __is_same(U<T>, int)))",
       "indeterminate template <class> void g(type-parameter-0-0, _BitInt(8 + __is_same(U<T>, int)))::<operands>"],
      note="WP-106 FR2 (WA1 / n05 / Kiln WP-3736): DependentBitInt width profile holds U<T> in signature.")
indet("_", "typeof-unqual-bitint-body",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class T> int g(T) { using X = _BitInt(8 + __is_same(U<T>, int)); return (int)(X)256; }",
      ["indeterminate U",
       "indeterminate template <class> int g(type-parameter-0-0)",
       "indeterminate template <class> int g(type-parameter-0-0)::<operands>"],
      note="WP-106 FR2 (WA1 / n06 / Kiln WP-3736): DependentBitInt width profile holds U<T> in body.")
indet("_", "typeof-unqual-bitint-direct",
      "template <class T> void g(T, _BitInt(8 + __is_same(__typeof_unqual__(T), int)));",
      ["indeterminate template <class> void g(type-parameter-0-0, _BitInt(8 + __is_same(typeof_unqual(T), int)))",
       "indeterminate template <class> void g(type-parameter-0-0, _BitInt(8 + __is_same(typeof_unqual(T), int)))::<operands>"],
      note="WP-106 FR2 (WA1 / n07 / Kiln WP-3736): DependentBitInt width profile holds __typeof_unqual__(T) directly.")
indet("_", "typeof-unqual-concept-bitint",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class T> concept C = __is_const(T);\n"
      "template <class T> auto g(T t) -> decltype(static_cast<_BitInt(8 + C<U<T>>)>(1));",
      ["indeterminate U",
       "indeterminate template <class> decltype(static_cast<_BitInt(8 + C<U<T>>)>(1)) g(type-parameter-0-0)",
       "indeterminate template <class> decltype(static_cast<_BitInt(8 + C<U<T>>)>(1)) g(type-parameter-0-0)::<operands>"],
      note="WP-106 FR2 (WA1 / n14 / Kiln WP-3736): nested DependentBitInt width profile inside decltype(static_cast<...>(1)).")
indet("_", "typeof-unqual-bitint-cast-written-ref",
      "template <class X> struct Box { static constexpr int v = 0; };\n"
      "Box<_Atomic int> *clean_box;\n"
      "template <class T> void g(_BitInt(8 + Box<__typeof_unqual__(_Atomic int)>::v + sizeof(T)));\n"
      "template <class T> void caller_g() { g<T>(0); }",
      ["indeterminate template <class> void g(_BitInt(8 + Box<typeof_unqual(_Atomic(int))>::v + sizeof(T)))",
       "indeterminate template <class> void g(_BitInt(8 + Box<typeof_unqual(_Atomic(int))>::v + sizeof(T)))::<operands>",
       "indeterminate template <class> void caller_g()"],
      note="WP-106 FR2 (WA1 / Kiln WP-3735 + WP-3736): caller_g keys g's canonical DependentBitInt parameter (keys ignore spelling/bit-int and expr_profile ignores DeclRefExpr.qualifier); killed exclusively by profile_lost_sugar in expr_dep::profile.")
indet("_", "typeof-unqual-profile-order-pos1",
      "template <class T> auto g1(T t) -> decltype(static_cast<__typeof_unqual__(T)>(t));\n"
      "template <class T> auto g2(T t) -> decltype(static_cast<T>(t));\n"
      "template <class T> auto g3(T t) -> decltype(static_cast<T>(t));",
      ["indeterminate template <class> decltype(static_cast<typeof_unqual(T)>(t)) g1(type-parameter-0-0)",
       "indeterminate template <class> decltype(static_cast<typeof_unqual(T)>(t)) g1(type-parameter-0-0)::<operands>",
       "indeterminate template <class> decltype(static_cast<typeof_unqual(T)>(t)) g2(type-parameter-0-0)",
       "indeterminate template <class> decltype(static_cast<typeof_unqual(T)>(t)) g2(type-parameter-0-0)::<operands>",
       "indeterminate template <class> decltype(static_cast<typeof_unqual(T)>(t)) g3(type-parameter-0-0)",
       "indeterminate template <class> decltype(static_cast<typeof_unqual(T)>(t)) g3(type-parameter-0-0)::<operands>"],
      note="WP-106 FR2 (WA1 / o3_pos1 / Kiln WP-3736): 3 units sharing poisoned ProfileId are all indeterminate, independent of unit order.")

# WA2 & MF1: push_expr_scan via ExprArena::children_into + typed accessors
indet("_", "typeof-unqual-generic-assoc",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class T> auto f(T t) -> decltype(_Generic(t, T: 1, default: 2.0));\n"
      "template <class T> auto g(T t) -> decltype(_Generic(t, U<T>: 1, default: 2.0));\n"
      "auto h(int t) -> decltype(_Generic(t, __typeof_unqual__(_Atomic int): 1, default: 2.0));",
      ["indeterminate U",
       "indeterminate template <class> decltype(_Generic(t, U<T>: 1, default: 2.)) g(type-parameter-0-0)",
       "indeterminate template <class> decltype(_Generic(t, U<T>: 1, default: 2.)) g(type-parameter-0-0)::<operands>",
       "indeterminate h(int)",
       "indeterminate h(int)::<operands>"],
      note="WP-106 FR2 (WA2 / n01): GenericSelectionExpr association types scanned via generic_assocs (h has non-dependent decltype double so only push_expr_scan catches it); f stays determinate.")
indet("_", "typeof-unqual-generic-type-ctrl",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class T> auto f(T t) -> decltype(_Generic(T, int: 1, default: 2.0));\n"
      "template <class T> auto g(T t) -> decltype(_Generic(U<T>, int: 1, default: 2.0));\n"
      "auto h() -> decltype(_Generic(__typeof_unqual__(_Atomic int), int: 1, default: 2.0));",
      ["indeterminate U",
       "indeterminate template <class> decltype(_Generic(U<T>, int: 1, default: 2.)) g(type-parameter-0-0)",
       "indeterminate h()",
       "indeterminate h()::<operands>"],
      note="WP-106 FR2 (WA2 / n02): GenericSelectionExpr type-operand control scanned via generic_control (h has non-dependent decltype double so only push_expr_scan catches it); f stays determinate.")
differ("_", "generic-type-control-differ",
       "template <class T> auto g(T t) -> decltype(_Generic(T, int: 1, default: 2.0));",
       "template <class T> auto g(T t) -> decltype(_Generic(T, long: 1, default: 2.0));",
       ["removed template <class> decltype(_Generic(T, int: 1, default: 2.)) g(type-parameter-0-0)",
        "added template <class> decltype(_Generic(T, long: 1, default: 2.)) g(type-parameter-0-0)"],
       note="WP-106 FR2 (MF1 / n02): _Generic with type operand (no typeof) must not panic and must differ cleanly.")
indet("_", "typeof-unqual-choose-expr",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class T> auto f(T t) -> decltype(__builtin_choose_expr(1, (T *)0, 0));\n"
      "template <class T> auto g(T t) -> decltype(__builtin_choose_expr(1, (U<T> *)0, 0));\n"
      "auto h() -> decltype(__builtin_choose_expr(0, (__typeof_unqual__(_Atomic int) *)0, 0));",
      ["indeterminate U",
       "indeterminate template <class> decltype(__builtin_choose_expr(1, (U<T> *)0, 0)) g(type-parameter-0-0)",
       "indeterminate h()",
       "indeterminate h()::<operands>"],
      note="WP-106 FR2 (WA2 / n03): ChooseExpr arms scanned via children_into (h has non-dependent decltype int so only push_expr_scan catches the untaken arm); f stays determinate.")
indet("_", "typeof-unqual-stmtexpr-body",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class T> int g(T t) { using X = decltype(({ (U<T> *)0; })); return __is_same(X, int *); }\n"
      "int h() { using X = decltype(({ (__typeof_unqual__(_Atomic int) *)0; 0; })); return (int)sizeof(X); }",
      ["indeterminate U",
       "indeterminate template <class> int g(type-parameter-0-0)",
       "indeterminate template <class> int g(type-parameter-0-0)::<operands>",
       "indeterminate h()",
       "indeterminate h()::<operands>"],
      note="WP-106 FR2 (WA2 / n04): StmtExpr body scanned via stmt_expr_body and push_stmt_scan (h has non-dependent decltype int so only push_expr_scan catches it).")

# WA3 (Kiln WP-3735 / K1): _Atomic and address-space qualifiers
indet("_", "typeof-unqual-atomic-nondep",
      "__typeof_unqual__(_Atomic int) *v;",
      ["indeterminate v"],
      note="WP-106 FR2 (WA3 / n25 / Kiln WP-3735): non-dependent __typeof_unqual__(_Atomic int) refused until Kiln WP-3735 strips _Atomic.")
indet("_", "typeof-unqual-atomic-dep",
      "template <class T> struct S { __typeof_unqual__(_Atomic(T)) *m; };",
      ["indeterminate S::m"],
      note="WP-106 FR2 (WA3 / n26 / Kiln WP-3735): dependent __typeof_unqual__(_Atomic(T)) refused until Kiln WP-3735 strips _Atomic.")
indet("_", "typeof-unqual-addrspace-nondep",
      "__typeof_unqual__(__attribute__((address_space(1))) int) *v;",
      ["indeterminate v"],
      note="WP-106 FR2 (WA3 / n27 / Kiln WP-3735): non-dependent __typeof_unqual__(address_space(1) int) refused until Kiln WP-3735 strips address spaces.")

# SF1: C++ pair pins for W1 and W2 (p03, p12, p21, p22, p27 + direct requires-clause kills + e08)
differ("_", "ctad-new-differ",
       "template <class T> auto g(T t) -> decltype(new A(t));",
       "template <class T> auto g(T t) -> decltype(new K(t));",
       ["removed template <class> decltype(...) g(type-parameter-0-0)",
        "added template <class> decltype(...) g(type-parameter-0-0)"],
       pre="template <class T> struct A { A(T); };\ntemplate <class T> struct K { K(T); };",
       note="WP-106 FR2 (SF1 / p03): decltype(new A(t)) vs decltype(new K(t)) differs determinately.")
differ("_", "ctad-new-after-differ",
       "template <class T> auto g(T t) -> decltype(new A(t));",
       "template <class T> auto g(T t) -> decltype(new K(t));",
       ["removed template <class> decltype(...) g(type-parameter-0-0)",
        "added template <class> decltype(...) g(type-parameter-0-0)"],
       pre="template <class T> struct A { A(T); };\ntemplate <class T> struct K { K(T); };\ntemplate <class T> auto f(T t) -> decltype(new A(t));",
       note="WP-106 FR2 (SF1 / p12): decltype(new A(t)) vs decltype(new K(t)) after f(new A(t)) differs determinately.")
equal("_", "ctad-new-same-equal",
      "template <class T> struct A { A(T); };\ntemplate <class T> auto g(T t) -> decltype(new A(t));",
      "template <class T> struct A { A(T); };\ntemplate <class T> auto g(T t) -> decltype(new A(t));",
      note="WP-106 FR2 (SF1 / e08): identical decltype(new A(t)) is equal and determinate.")
indet("_", "typeof-unqual-body-targ-alias",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class T> int h(T);\n"
      "template <class T> int g(T t) { return h<U<T>>(t); }",
      ["indeterminate U",
       "indeterminate template <class> int g(type-parameter-0-0)"],
      note="WP-106 FR2 (SF1 / p21): W2 body call template arg h<U<T>>(t).")
indet("_", "typeof-unqual-sig-targ-profile",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class T> int h(T);\n"
      "template <class T> auto g(T t) -> decltype(h<U<T>>(t));",
      ["indeterminate U",
       "indeterminate template <class> decltype(h<U<T>>(t)) g(type-parameter-0-0)",
       "indeterminate template <class> decltype(h<U<T>>(t)) g(type-parameter-0-0)::<operands>"],
      note="WP-106 FR2 (SF1 / p22): W2 signature decltype(h<U<T>>(t)).")
indet("_", "typeof-unqual-body-targ-inst",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class T> int h(T);\n"
      "template <class T> int g(T t) { return h<U<T>>(t); }\n"
      "template int g<const int>(const int);",
      ["indeterminate U",
       "indeterminate template <class> int g(type-parameter-0-0)"],
      note="WP-106 FR2 (SF1 / p27): W2 body call h<U<T>>(t) with explicit instantiation g<const int>.")
indet("_", "typeof-unqual-functional-cast-requires-clause",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class T> void f(T t) requires (sizeof(T(t)) > 0);\n"
      "template <class T> void g(T t) requires (sizeof(U<T>(t)) > 0);\n"
      "template <class T> void caller_f(T t) { f(t); }\n"
      "template <class T> void caller_g(T t) { g(t); }",
      ["indeterminate U",
       "indeterminate template <class> void g(type-parameter-0-0) requires (sizeof (U<T>(t)) > 0)",
       "indeterminate template <class> void caller_g(type-parameter-0-0)"],
      note="WP-106 FR2 (SF1 / W1): caller_g keys g via expr_profile::walk only, killing CXXUnresolvedConstructExpr canonical(t) mutant while caller_f stays determinate.")
indet("_", "typeof-unqual-call-args-requires-clause",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class X> constexpr bool h(X) { return true; }\n"
      "template <class T> void f(T t) requires (h<T>(t));\n"
      "template <class T> void g(T t) requires (h<U<T>>(t));\n"
      "template <class T> void caller_f(T t) { f(t); }\n"
      "template <class T> void caller_g(T t) { g(t); }",
      ["indeterminate U",
       "indeterminate template <class> void g(type-parameter-0-0) requires (h<U<T>>(t))",
       "indeterminate template <class> void caller_g(type-parameter-0-0)"],
      note="WP-106 FR2 (SF1 / W2): caller_g keys g via expr_profile::walk -> write_args(!unit_level), killing W2 non-unit_level mutant while caller_f stays determinate.")

# SF2: Reviewer probes n08-n13, n15, n20, n29-n31 + surviving scan-arm mutant kills (X04, X06, X07, X08, X11, X12)
indet("_", "typeof-unqual-concept-requires",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class T> concept C = __is_const(T);\n"
      "template <class T> requires C<U<T>> void g(T);",
      ["indeterminate U",
       "indeterminate template <class> requires C<U<T>> void g(type-parameter-0-0)"],
      note="WP-106 FR2 (SF2 / n08): concept requires-clause C<U<T>>.")
indet("_", "typeof-unqual-concept-noexcept",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class T> concept C = __is_const(T);\n"
      "template <class T> void g(T) noexcept(C<U<T>>);",
      ["indeterminate U",
       "indeterminate template <class> void g(type-parameter-0-0)"],
      note="WP-106 FR2 (SF2 / n09): noexcept(C<U<T>>).")
indet("_", "typeof-unqual-trait-noexcept",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class T> void g(T) noexcept(__is_const(U<T>));",
      ["indeterminate U",
       "indeterminate template <class> void g(type-parameter-0-0)"],
      note="WP-106 FR2 (SF2 / n10): noexcept(__is_const(U<T>)).")
indet("_", "typeof-unqual-explicit-bool",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "struct S { template <class T> explicit(__is_const(U<T>)) S(T); };",
      ["indeterminate U",
       "indeterminate template <class> S::S(type-parameter-0-0)"],
      note="WP-106 FR2 (SF2 / n11): explicit(__is_const(U<T>)).")
indet("_", "typeof-unqual-nttp-default",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class T, int N = __is_const(U<T>)> int g(T) { return N; }",
      ["indeterminate U",
       "indeterminate template <class, int> int g(type-parameter-0-0)"],
      note="WP-106 FR2 (SF2 / n12): NTTP default argument __is_const(U<T>).")
indet("_", "typeof-unqual-concept-body",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class T> concept C = __is_const(T);\n"
      "template <class T> int g(T) { return C<U<T>>; }",
      ["indeterminate U",
       "indeterminate template <class> int g(type-parameter-0-0)"],
      note="WP-106 FR2 (SF2 / n13): concept-id C<U<T>> in function body.")
indet("_", "typeof-unqual-instdep-nondep-decltype",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class T> auto g(T t) -> decltype((void)static_cast<U<T> &>(t), 0);",
      ["indeterminate U",
       "indeterminate template <class> decltype((void)static_cast<U<T> &>(t) , 0) g(type-parameter-0-0)",
       "indeterminate template <class> decltype((void)static_cast<U<T> &>(t) , 0) g(type-parameter-0-0)::<operands>"],
      note="WP-106 FR2 (SF2 / n15): instantiation-dependent non-type-dependent decltype.")
indet("_", "typeof-unqual-base-spec",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class X> struct Bx {};\n"
      "template <class T> struct S : Bx<U<T>> {};",
      ["indeterminate U",
       "indeterminate S"],
      note="WP-106 FR2 (SF2 / n20): base-specifier Bx<U<T>>.")
indet("_", "typeof-unqual-type-constraint",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class V, class T> concept C = __is_const(T);\n"
      "template <class T, C<U<T>> V> void g(T, V);",
      ["indeterminate U",
       "indeterminate template <class, C<U<T>>> void g(type-parameter-0-0, type-parameter-0-1)"],
      note="WP-106 FR2 (SF2 / n29): type-constraint C<U<T>> on template parameter.")
indet("_", "typeof-unqual-trailing-requires",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class T> concept C = __is_const(T);\n"
      "template <class T> void g(T) requires C<U<T>>;",
      ["indeterminate U",
       "indeterminate template <class> void g(type-parameter-0-0) requires C<U<T>>"],
      note="WP-106 FR2 (SF2 / n30): trailing requires-clause C<U<T>>.")
indet("_", "typeof-unqual-nttp-type",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class T, U<T> *N> void g(T);",
      ["indeterminate U",
       "indeterminate template <class, type-parameter-0-0 *> void g(type-parameter-0-0)"],
      note="WP-106 FR2 (SF2 / n31): NTTP type U<T> *.")
indet("_", "typeof-unqual-declref-targs-scan",
      "template <class X> constexpr int v = 0;\n"
      "constexpr int k = v<_Atomic int>;\n"
      "auto f() -> decltype(v<_Atomic int>);\n"
      "auto g() -> decltype(v<__typeof_unqual__(_Atomic int)>);",
      ["indeterminate g()", "indeterminate g()::<operands>"],
      note="WP-106 FR2 (SF2 / X04): v<_Atomic int> is instantiated cleanly first; non-dependent DeclRefExpr template_args inside decltype (canonical type const int) kills r.template_args scan mutant while f and v stay determinate.")
indet("_", "typeof-unqual-typetrait-scan",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class T> void f(T, char (*)[1 + __is_const(T)]);\n"
      "template <class T> void g(T, char (*)[1 + __is_const(U<T>)]);",
      ["indeterminate U",
       "indeterminate template <class> void g(type-parameter-0-0, char (*)[1 + __is_const(T)])"],
      note="WP-106 FR2 (SF2 / X06): TypeTraitExpr arguments scan in push_expr_scan while f stays determinate.")
indet("_", "typeof-unqual-sizeof-type-scan",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class T> struct Sz { char a[1 + __is_const(T)]; };\n"
      "template <class T> void f(T, char (*)[sizeof(Sz<T>)]);\n"
      "template <class T> void g(T, char (*)[sizeof(Sz<U<T>>)]);",
      ["indeterminate U",
       "indeterminate template <class> void g(type-parameter-0-0, char (*)[sizeof(Sz<T>)])"],
      note="WP-106 FR2 (SF2 / X07): UnaryExprOrTypeTraitExpr trait_type_arg scan in push_expr_scan while f stays determinate.")
indet("_", "typeof-unqual-requires-expr-scan",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class T> void f(T, char (*)[1 + requires { requires __is_const(T); }]);\n"
      "template <class T> void g(T, char (*)[1 + requires { requires __is_const(U<T>); }]);",
      ["indeterminate U",
       "indeterminate template <class> void g(type-parameter-0-0, char (*)[1 + requires { requires __is_const(T); }])"],
      note="WP-106 FR2 (SF2 / X08): RequiresExpr scan in push_expr_scan while f stays determinate.")
indet("_", "typeof-unqual-nns-body",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class T> struct Box { static constexpr int v = 0; };\n"
      "template <class T> int f(T) { return Box<T>::v; }\n"
      "template <class T> int g(T) { return Box<U<T>>::v; }",
      ["indeterminate U",
       "indeterminate template <class> int g(type-parameter-0-0)"],
      note="WP-106 FR2 (SF2 / X11): write_canonical_nns lost_sugar_nns_cause scan on DependentScopeDeclRefExpr Box<U<T>>::v while f stays determinate.")
indet("_", "typeof-unqual-tname-ctad-requires",
      "template <class X> struct Outer { template <class V> struct A { A(V); }; };\n"
      "Outer<_Atomic int> *clean_outer;\n"
      "template <class T> void f(T t) requires (sizeof(Outer<_Atomic int>::A(t)) > 0);\n"
      "template <class T> void g(T t) requires (sizeof(Outer<__typeof_unqual__(_Atomic int)>::A(t)) > 0);\n"
      "template <class T> void caller_f(T t) { f(t); }\n"
      "template <class T> void caller_g(T t) { g(t); }",
      ["indeterminate template <class> void f(type-parameter-0-0) requires (sizeof (Outer<_Atomic(int)>::<dependent type>(t)) > 0)",
       "indeterminate template <class> void g(type-parameter-0-0) requires (sizeof (Outer<typeof_unqual(_Atomic(int))>::<dependent type>(t)) > 0)",
       "indeterminate template <class> void caller_g(type-parameter-0-0)"],
      note="WP-106 FR2 (SF2 / X12): Outer<_Atomic int> is clean; caller_g keys g via expr_profile::ctad -> write_template_name(Qualified), killing lost_sugar_tname_cause mutant while caller_f stays determinate.")

# SF3 (X09): non-class template name vs class template in can_acquire_top_level_quals
indet("_", "typeof-unqual-ttp-spec",
      "template <template <class> class TT, class T> struct S { __typeof_unqual__(TT<T>) *m; };",
      ["indeterminate S::m"],
      note="WP-106 FR2 (SF3 / X09): template-template parameter specialisation TT<T> can instantiate to a cv-qualified type -> indeterminate.")
equal("_", "typeof-unqual-class-template-equal",
      "template <class T> struct S { W<T> m; };",
      "template <class T> struct S { __typeof_unqual__(W<T>) m; };",
      pre="template <class T> struct W {};",
      note="WP-106 FR2 (SF3 / e04): class template specialisation W<T> cannot acquire top-level cv-qualifiers -> equal and determinate.")

# SF4 (X13 & X14): pin templ.rs:420 and expr_profile.rs:331
indet("_", "typeof-unqual-partial-spec-written-expr",
      "template <class X> constexpr int v = 0;\n"
      "constexpr int k = v<_Atomic int>;\n"
      "template <class T, int N> struct F {};\n"
      "template <class T> struct F<T, v<__typeof_unqual__(_Atomic int)>> { static constexpr int m = 1; };",
      ["indeterminate F<type-parameter-0-0, 0>",
       "indeterminate F<type-parameter-0-0, 0>::<operands>"],
      note="WP-106 FR2 (SF4 / X13): v<_Atomic int> is clean, pi.args holds canonical Value(0), and own_spelling::profiled_expr skips non-dependent r.template_args; only templ.rs:420 scanning args_as_written catches it.")
indet("_", "typeof-unqual-requires-args-each",
      "template <class T> using U = __typeof_unqual__(T);\n"
      "template <class T, int N> constexpr bool h(T) { return true; }\n"
      "template <class T> void f(T t) requires (h<T, 1>(t));\n"
      "template <class T> void g(T t) requires (h<U<T>, 1>(t));\n"
      "template <class T> void caller_f(T t) { f(t); }\n"
      "template <class T> void caller_g(T t) { g(t); }",
      ["indeterminate U",
       "indeterminate template <class> void g(type-parameter-0-0) requires (h<U<T>, 1>(t))",
       "indeterminate template <class> void caller_g(type-parameter-0-0)"],
      note="WP-106 FR2 (SF4 / X14): caller_g keys g via expr_profile::push_args ARGS_EACH branch, killing expr_profile.rs:331 mutant while caller_f stays determinate.")


def write_all():
    written = 0
    for root, short, row, a, b, expect, opts in TESTS:
        d = os.path.join(ROOT, root, short, row)
        os.makedirs(d, exist_ok=True)
        header = []
        if opts.get("std"):
            header.append(f"// std: {opts['std']}")
        if opts.get("target"):
            header.append(f"// target: {opts['target']}")
        if opts.get("args"):
            header.append(f"// args: {opts['args']}")
        if opts.get("errors"):
            header.append("// errors: yes")
        header.append('#include "side.h"')
        if opts.get("note"):
            header.append(f"// {opts['note']}")
        body = []
        if opts.get("pre"):
            body.append(opts["pre"])
        if b is None:
            body.append(a)
        else:
            body.append("#ifdef B")
            body.append(b)
            body.append("#else")
            body.append(a)
            body.append("#endif")
        if opts.get("post"):
            body.append(opts["post"])
        src = "\n".join(header + body) + "\n"
        with open(os.path.join(d, "t.cpp"), "w") as f:
            f.write(src)
        exp_path = os.path.join(d, "expect.txt")
        if expect:
            with open(exp_path, "w") as f:
                f.write("\n".join(expect) + "\n")
        else:
            if os.path.exists(exp_path):
                os.remove(exp_path)
        written += 1
    print(f"wrote {written} test directories")


if __name__ == "__main__":
    write_all()
