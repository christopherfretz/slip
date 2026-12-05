# Clang-19 proofs for design 267r. Run: python3 -I prove.py
# For each case: pre (no -DB) and post (-DB) compile; with -DPROOF the
# static_assert passes on pre and fires on post ("MEANING CHANGED"), or,
# for a "compiles" case, both just compile.
import subprocess, os, tempfile
OUT = os.path.dirname(os.path.abspath(__file__))
CLANG = "/usr/bin/clang++-19"
HEAD = r'''struct B0 { using type = void; static constexpr int value = 0; };
template <class> struct F : B0 {};
template <template <class> class> struct FT : B0 {};
template <auto> struct W {};
struct Base { struct X { template <class> struct Z : B0 {}; int m; }; static constexpr int k = 0; };
namespace n { struct S : Base {
#ifndef B
  struct X { template <class> struct Z : B0 {}; int m; };
  static constexpr int k = 0;
#else
  struct h { template <class> struct Z : B0 {}; int m; };
  static constexpr int h7 = 0;
#endif
}; }
template <class...> using void_t = void;
'''
CHK_X = 'static_assert(!__is_same(typename T::X, Base::X), "binds Base::X");'
CHK_Z = 'static_assert(!__is_same(typename T::X::template Z<int>, Base::X::Z<int>), "binds Base::X::Z");'
CHK_K = 'static_assert(&T::k != &Base::k, "binds Base::k");'
SZ = "decltype(sizeof 0) = 0"
def partial(args, chk, prim="class = void"):
    return (f"template <class T, {prim}> struct PP {{ static constexpr int v = 0; }};\n"
            f"template <class T> struct PP<T, {args}> {{ static constexpr int v = 1;\n#ifdef PROOF\n {chk}\n#endif\n}};\n"
            "static_assert(PP<n::S>::v == 1, \"the partial is selected\");\n")
C = {}
# --- re-check 1's nine wrong answers (WA-2a, WA-2b) ---
C['wa2a_ttp_in_typedef_qualifier'] = partial("typename FT<T::X::template Z>::type", CHK_Z)
C['wa2a_ttp_in_alias_argument'] = partial("void_t<typename FT<T::X::template Z>::type>", CHK_Z)
C['wa2a_ttp_in_expression_root'] = partial("sizeof(typename FT<T::X::template Z>::type *) * 0", CHK_Z, SZ)
C['wa2a_ttp_in_bound'] = partial("sizeof(char[1 + FT<T::X::template Z>::value]) * 0", CHK_Z, SZ)
C['wa2b_bound_sizeof_type'] = partial("sizeof(char[sizeof(typename T::X)]) * 0", CHK_X, SZ)
C['wa2b_bound_in_type_root'] = ("template <class> struct E5 { using type = void; };\n"
    + partial("typename E5<char[sizeof(typename T::X)]>::type", CHK_X))
C['wa2b_bound_qualifier_argument'] = partial("sizeof(char[1 + F<typename T::X>::value]) * 0", CHK_X, SZ)
C['wa2b_bound_variable_template'] = ("template <class U> constexpr auto vt = F<U>::value;\n"
    + partial("sizeof(char[1 + vt<typename T::X>]) * 0", CHK_X, SZ))
C['wa2b_bound_value_binding'] = partial("sizeof(char[1 + T::k]) * 0", CHK_K, SZ)
# --- MF-2: the changed name is not the root's first ---
C['mf2_second_name_differs'] = ("template <class, class> struct E2 : B0 {};\n"
    + partial("typename E2<B0, typename T::X>::type", CHK_X))
# --- N-8: the binding is in another declaration's underlying type ---
C['n8_alias_underlying'] = ("template <class U> using A1 = typename F<typename U::X>::type;\n"
    + partial("A1<T>", CHK_X))
C['n8_member_typedef_underlying'] = ("template <class U> struct E3 { using type = typename F<typename U::X>::type; };\n"
    + partial("typename E3<T>::type", CHK_X))
# --- new in 267r: a binding no root slot holds (the partial's own
#     non-type parameter type, substituted by the match: CWG 1558, Kiln WP-4210)
C['r_head_nttp_type'] = (
    "template <class T, void * = nullptr> struct PP { static constexpr int v = 0; };\n"
    "template <class T, void_t<typename T::X> *P> struct PP<T *, P> { static constexpr int v = 1;\n"
    "#ifdef PROOF\n " + CHK_X + "\n#endif\n};\n"
    "static_assert(PP<n::S *>::v == 1, \"the partial is selected\");\n")
C['r_head_nttp_type_value'] = (
    "template <class T, int = 0> struct PP { static constexpr int v = 0; };\n"
    "template <class T, decltype(T::k) P> struct PP<T *, P> { static constexpr int v = 1;\n"
    "#ifdef PROOF\n " + CHK_K + "\n#endif\n};\n"
    "static_assert(PP<n::S *>::v == 1, \"the partial is selected\");\n")
# --- new in 267r: the same class in further positions, to show the list is open ---
C['r_ttp_default_in_qualifier'] = ("template <template <class> class TT, class = TT<int>> struct FD : B0 {};\n"
    + partial("typename FD<T::X::template Z>::type", CHK_Z))
C['r_bound_in_function_type'] = partial("void_t<void (*)(char (*)[1 + T::k])>", CHK_K)
C['r_noexcept_operand'] = partial("void_t<void (*)() noexcept(noexcept(typename T::X()))>", CHK_X)
C['r_designator'] = ("struct Agg { int a; };\n"
    + partial("void_t<decltype(Agg{.a = T::k})>", CHK_K))
C['r_alignof_in_bound'] = partial("void_t<char[alignof(typename T::X)]>", CHK_X)
# --- fix round 3 (design 267r2 step 4, MF-1): re-check 1's probes, landed ---
C['wa2_control_no_bound_type'] = partial("sizeof(W<F<typename T::X>::value>) * 0", CHK_X, SZ)
C['wa2_control_no_bound_value'] = partial("sizeof(W<T::k>) * 0", CHK_K, SZ)
C['template_name_in_qualifier'] = partial("typename T::X::template Z<int>::type", CHK_Z)
C['decltype_in_alias_arg'] = partial("void_t<decltype(typename F<typename T::X>::type())>", CHK_X)
C['using_decl_dependent_base'] = ("template <class U> struct G : U { using typename U::X; };\n"
    + partial("typename F<typename G<T>::X>::type", CHK_X))
C['nested_alias_underlying'] = ("template <class U> using A1 = typename F<typename U::X>::type;\n"
    "template <class U> using A2 = A1<U>;\n" + partial("void_t<A2<T>>", CHK_X))
# --- fix round 3 (step 8, N-1): a qualified template name in a dependent qualifier ---
C['qtn_qualifier_argument'] = ("template <class> struct E4 { template <class> struct Z : B0 {}; };\n"
    + partial("typename E4<typename T::X>::template Z<int>::type", CHK_X))
# --- fix round 3 (N-5 variants): a binding in a root's bound that no
#     ordinary operand holds: a function type's `noexcept` operand, a
#     vector size (folded), a lambda's `noexcept` (closure owner) ---
C['noexcept_in_root'] = partial("void_t<void (*)() noexcept(sizeof(typename T::X) > 0)>", CHK_X)
C['vector_size_in_root'] = partial(
    "void_t<int __attribute__((vector_size(sizeof(typename T::X) * 4)))>", CHK_X)
C['lambda_noexcept_in_root'] = partial(
    "void_t<decltype([]() noexcept(sizeof(typename T::X) > 0) {})>", CHK_X)
# --- compiles only: an entry the match does not reach (an empty expansion) ---
N = {}
N['r_empty_expansion_not_reached'] = (
    "template <class...> struct L {};\n"
    "template <class T, class Q, class = void> struct PE { static constexpr int v = 0; };\n"
    "template <class T, class... Ts> struct PE<T, L<Ts...>, void_t<typename Ts::X...>> { static constexpr int v = 1; };\n"
    "static_assert(PE<n::S, L<>>::v == 1, \"matched with no element: Ts::X is never looked up\");\n"
    "static_assert(PE<n::S, L<n::S>>::v == 1, \"matched with one element\");\n")
def run(path, *defs):
    r = subprocess.run([CLANG, "-std=c++20", "-fsyntax-only", *defs, path], capture_output=True, text=True)
    return r.returncode == 0, [l.replace(OUT + "/", "") for l in r.stderr.splitlines() if "error" in l][:1]
lines = []; bad = 0
for name, body in C.items():
    p = os.path.join(OUT, name + ".cpp")
    open(p, "w").write(HEAD + body)
    pre, _ = run(p); post, _ = run(p, "-DB")
    ppre, _ = run(p, "-DPROOF"); ppost, why = run(p, "-DPROOF", "-DB")
    ok = pre and post and ppre and not ppost and any("binds Base::" in line for line in why)
    bad += not ok
    lines.append(f"{name:36} pre={pre} post={post} proof_pre={ppre} proof_post_fires={not ppost} -> {'MEANING CHANGED' if ok else 'NOT PROVED'}")
    lines += [f"    {w}" for w in why]
for name, body in N.items():
    p = os.path.join(OUT, name + ".cpp")
    open(p, "w").write(HEAD + body)
    pre, e1 = run(p); post, e2 = run(p, "-DB")
    bad += not (pre and post)
    lines.append(f"{name:36} pre={pre} post={post} -> {'COMPILES' if pre and post else 'FAILS'}")
    lines += [f"    {w}" for w in e1 + e2]
# --- fix round 3: whole files with their own head (rule tables in the tests) ---
# enum_in_qualifier_arg (step 4): `-DB` renames the enumeration `K` to `h6`.
# rows_keep_their_order_image (step 12): `-DB` exchanges what `X` and `Y`
# declare, so the partial's two rows bind the other member each.
W = {}
W['enum_in_qualifier_arg'] = (HEAD.replace(
    "struct Base { struct X", "struct Base { enum K { k0 }; struct X").replace(
    "  static constexpr int k = 0;\n#else", "  static constexpr int k = 0;\n  enum K { k0 };\n#else").replace(
    "  static constexpr int h7 = 0;\n#endif", "  static constexpr int h7 = 0;\n  enum h6 { k0 };\n#endif")
    + partial("typename F<typename T::K>::type",
              'static_assert(!__is_same(typename T::K, Base::K), "binds Base::K");'),
    "binds Base::K")
W['rows_keep_their_order_image'] = (r"""template <class...> using void_t = void;
namespace n { struct S {
#ifndef B
  struct X { char a[1]; };
  struct Y { char a[2]; };
#else
  struct Y { char a[1]; };
  struct X { char a[2]; };
#endif
}; }
template <class T, class = void> struct PP { static constexpr int v = 0; };
template <class T> struct PP<T, void_t<typename T::X, typename T::Y>> { static constexpr int v = 1;
#ifdef PROOF
 static_assert(sizeof(typename T::X) == 1, "binds the other member");
#endif
};
static_assert(PP<n::S>::v == 1, "the partial is selected");
""", "binds the other member")
for name, (text, want) in W.items():
    p = os.path.join(OUT, name + ".cpp")
    open(p, "w").write(text)
    pre, _ = run(p); post, _ = run(p, "-DB")
    ppre, _ = run(p, "-DPROOF"); ppost, why = run(p, "-DPROOF", "-DB")
    ok = pre and post and ppre and not ppost and any(want in line for line in why)
    bad += not ok
    lines.append(f"{name:36} pre={pre} post={post} proof_pre={ppre} proof_post_fires={not ppost} -> {'MEANING CHANGED' if ok else 'NOT PROVED'}")
    lines += [f"    {w}" for w in why]
fixed = "r_bound_selection_in_root"
path = os.path.join(OUT, fixed + ".cpp")
pre, _ = run(path)
post, _ = run(path, "-DB")
proof_pre, _ = run(path, "-DPROOF")
proof_post, diagnostics = run(path, "-DPROOF", "-DB")
ok = pre and post and proof_pre and not proof_post and any(
    "binds Base::operator int" in line for line in diagnostics
)
bad += not ok
lines.append(f"{fixed:36} pre={pre} post={post} proof_pre={proof_pre} proof_post_fires={not proof_post} -> {'MEANING CHANGED' if ok else 'NOT PROVED'}")
lines.extend(f"    {line}" for line in diagnostics)
with open(os.path.join(OUT, "positions-head.h")) as f:
    position_head = f.read()
with open(os.path.join(OUT, "positions.tsv")) as f:
    positions = [line.strip().split("\t") for line in f]
with open(os.path.join(OUT, "positions-wrappers.txt")) as f:
    wrappers = [line.strip() for line in f]
assert (len(positions), len(wrappers)) == (9, 4), "incomplete binding position cross"
checks = {"X": CHK_X, "X::Z": CHK_Z, "k": CHK_K}
with tempfile.TemporaryDirectory() as scratch:
    for position, (_, member, ty) in enumerate(positions, 1):
        for wrapper, form in enumerate(wrappers, 1):
            slot = form.replace("{type}", ty)
            label = f"position-{position}-wrapper-{wrapper}"
            path = os.path.join(scratch, label + ".cpp")
            with open(path, "w") as f:
                f.write(position_head + f"""
template<class T> struct P<T, {slot}> {{
  static constexpr int v = 1;
#ifdef PROOF
  {checks[member]}
#endif
}};
static_assert(P<n::S>::v == 1);
""")
            pre, _ = run(path)
            post, _ = run(path, "-DB")
            proof_pre, _ = run(path, "-DPROOF")
            proof_post, diagnostics = run(path, "-DPROOF", "-DB")
            ok = pre and post and proof_pre and not proof_post and any(
                f"binds Base::{member}" in line for line in diagnostics
            )
            bad += not ok
            lines.append(f"{label:36} pre={pre} post={post} proof_pre={proof_pre} proof_post_fires={not proof_post} -> {'MEANING CHANGED' if ok else 'NOT PROVED'}")
            lines.extend(f"    {line.replace(path, label + '.cpp')}" for line in diagnostics)
lines.append(f"{len(C) + len(N) + len(W) + 1 + len(positions) * len(wrappers)} cases, {bad} not proved")
open(os.path.join(OUT, "proofs.txt"), "w").write("\n".join(lines) + "\n")
print("\n".join(lines))
raise SystemExit(1 if bad else 0)
