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
lines.append(f"{len(C) + len(N) + 1 + len(positions) * len(wrappers)} cases, {bad} not proved")
open(os.path.join(OUT, "proofs.txt"), "w").write("\n".join(lines) + "\n")
print("\n".join(lines))
raise SystemExit(1 if bad else 0)
