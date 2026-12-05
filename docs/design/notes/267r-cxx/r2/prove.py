# Clang-19 proofs for re-check 2's probes of WP-267 (review-267r2), landed in
# fix round 3 (design 267r2 step 5). Run: python3 -I prove.py
# Generated cases: pre and post (-DB) compile, the control (-Dn=m) compiles,
# -DPROOF passes on pre and fires on post ("MEANING CHANGED").
# Hand-written cases (H): the folded guards compile on pre and control (no
# binding changes; only the control is tested); `swap_direct` is a pre/post
# pair whose PROOF passes on pre and fires on post.
import subprocess, os
OUT = os.path.dirname(os.path.abspath(__file__))
CLANG = "/usr/bin/clang++-19"
HEAD = r'''struct B0 { using type = void; static constexpr int value = 0; };
template <class> struct F : B0 {};
template <class...> using void_t = void;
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
#define MX(a) a
'''
CHK_X = 'static_assert(!__is_same(typename T::X, Base::X), "binds Base::X");'
CHK_K = 'static_assert(&T::k != &Base::k, "binds Base::k");'
def partial(args, chk, pre=""):
    return (pre + "template <class T, class = void> struct PP { static constexpr int v = 0; };\n"
            f"template <class T> struct PP<T, {args}> {{ static constexpr int v = 1;\n#ifdef PROOF\n {chk}\n#endif\n}};\n"
            "static_assert(PP<n::S>::v == 1, \"selected\");\n")
C = {}
C['alias_default'] = partial("ED<T>", CHK_X, "template <class U, class V = typename U::X> using ED = void;\n")
C['alias_default_in_void_t'] = partial("void_t<ED<T>>", CHK_X, "template <class U, class V = typename U::X> using ED = void;\n")
C['alias_default_nested'] = partial("void_t<typename F<ED<T>>::type>", CHK_X, "template <class U, class V = typename U::X> using ED = void;\n")
C['member_alias_of_class_template'] = partial("void_t<typename Tr<int>::template R<T>>", CHK_X,
    "template <class> struct Tr { template <class V> using R = typename V::X; };\n")
C['member_alias_dependent_outer'] = partial("void_t<typename Tr<T>::template R<int>>", CHK_X,
    "template <class W> struct Tr { template <class V> using R = typename W::X; };\n")
C['dependent_base'] = partial("void_t<typename D<T>::X>", CHK_X, "template <class U> struct D : U {};\n")
C['dependent_base_template_member'] = partial("void_t<typename D<T>::X::template Z<int>>", CHK_X, "template <class U> struct D : U {};\n")
C['pack_second'] = ("template <class...> struct L {};\n"
    "template <class T, class = void> struct PV { static constexpr int v = 0; };\n"
    "template <class... Ts> struct PV<L<Ts...>, void_t<typename Ts::X...>> { static constexpr int v = 1;\n#ifdef PROOF\n"
    " static_assert((!__is_same(typename Ts::X, Base::X) || ...), \"binds Base::X\");\n#endif\n};\n"
    "static_assert(PV<L<Base, n::S>>::v == 1, \"selected\");\n")
C['pack_in_alias_expansion'] = ("template <class...> struct L {};\n"
    "template <class... U> using VX = void_t<typename U::X...>;\n"
    "template <class T, class = void> struct PV { static constexpr int v = 0; };\n"
    "template <class... Ts> struct PV<L<Ts...>, VX<Ts...>> { static constexpr int v = 1;\n#ifdef PROOF\n"
    " static_assert((!__is_same(typename Ts::X, Base::X) || ...), \"binds Base::X\");\n#endif\n};\n"
    "static_assert(PV<L<Base, n::S>>::v == 1, \"selected\");\n")
C['member_partial'] = ("template <class A> struct O {\n"
    " template <class T, class = void> struct I { static constexpr int v = 0; };\n"
    " template <class T> struct I<T, void_t<typename T::X>> { static constexpr int v = 1;\n#ifdef PROOF\n " + CHK_X + "\n#endif\n };\n};\n"
    "static_assert(O<int>::I<n::S>::v == 1, \"selected\");\n")
C['member_partial_outer_binding'] = ("template <class A> struct O {\n"
    " template <class T, class = void> struct I { static constexpr int v = 0; };\n"
    " template <class T> struct I<T, void_t<typename A::X, T>> { static constexpr int v = 1;\n#ifdef PROOF\n"
    " static_assert(!__is_same(typename A::X, Base::X), \"binds Base::X\");\n#endif\n };\n};\n"
    "static_assert(O<n::S>::I<int>::v == 1, \"selected\");\n")
C['head_alias_value'] = ("template <class U> using A = decltype(U::k);\n"
    "template <class T, int N> struct PH { static constexpr int v = 0; };\n"
    "template <class T, A<T> P> struct PH<T *, P> { static constexpr int v = 1;\n#ifdef PROOF\n " + CHK_K + "\n#endif\n};\n"
    "static_assert(PH<n::S *, 0>::v == 1, \"selected\");\n")
C['head_alias_type'] = ("template <class U> using VP = void_t<typename U::X> *;\n"
    "template <class T, void *N = nullptr> struct PH { static constexpr int v = 0; };\n"
    "template <class T, VP<T> P> struct PH<T *, P> { static constexpr int v = 1;\n#ifdef PROOF\n " + CHK_X + "\n#endif\n};\n"
    "static_assert(PH<n::S *>::v == 1, \"selected\");\n")
C['head_bound_operand'] = ("template <class T, auto N = nullptr> struct PH { static constexpr int v = 0; };\n"
    "template <class T, const char (*P)[sizeof(typename T::X)]> struct PH<T *, P> { static constexpr int v = 1;\n#ifdef PROOF\n " + CHK_X + "\n#endif\n};\n"
    "static_assert(PH<n::S *, (const char (*)[4])nullptr>::v == 1, \"selected\");\n")
# macro variants (Q2): expected fail closed or rejected
C['macro_qualifier_fn'] = partial("void_t<typename QX(T)>", CHK_X, "#define QX(T) T::X\n")
C['macro_object_like'] = partial("void_t<TXX>", CHK_X, "#define TXX typename T::X\n")
C['macro_nested_template_id'] = partial("void_t<typename F<MX(typename T::X)>::type>", CHK_X)
C['macro_whole_partial'] = ("template <class T, class = void> struct PP { static constexpr int v = 0; };\n"
    "#define PART(N) template <class T> struct PP<T, void_t<typename T::N>> { static constexpr int v = 1; PRF };\n"
    "#ifdef PROOF\n#define PRF " + CHK_X + "\n#else\n#define PRF\n#endif\n"
    "PART(X)\nstatic_assert(PP<n::S>::v == 1, \"selected\");\n")
C['macro_head_nttp'] = ("template <class T, void * = nullptr> struct PH { static constexpr int v = 0; };\n"
    "template <class T, void_t<MX(typename T::X)> *P> struct PH<T *, P> { static constexpr int v = 1;\n#ifdef PROOF\n " + CHK_X + "\n#endif\n};\n"
    "static_assert(PH<n::S *>::v == 1, \"selected\");\n")
C['macro_member_partial'] = ("template <class A> struct O {\n"
    " template <class T, class = void> struct I { static constexpr int v = 0; };\n"
    " template <class T> struct I<T, void_t<MX(typename T::X)>> { static constexpr int v = 1;\n#ifdef PROOF\n " + CHK_X + "\n#endif\n };\n};\n"
    "static_assert(O<int>::I<n::S>::v == 1, \"selected\");\n")
# guards (Q2g): constant bounds in roots
C['bound_deduced_array'] = ("template <class T> struct EX { static constexpr int v = 0; };\n"
    "template <class T, unsigned N> struct EX<T[N]> { static constexpr int v = 1;\n#ifdef PROOF\n static_assert(!__is_same(typename T::X, Base::X), \"binds Base::X\");\n#endif\n};\n"
    "static_assert(EX<n::S[3]>::v == 1, \"selected\");\n"
    "template <class T> struct PP { static constexpr int v = 0; };\n")
C['bound_constant_in_args'] = partial("void_t<typename T::X, char[4]>", CHK_X)
C['bound_array_of_member'] = partial("void_t<typename T::X[2]>", CHK_X)
# guard width (Q2): a literal in a head NTTP type, no binding in it
C['head_literal_operand'] = ("template <class, int> struct E4 { using type = int; };\n"
    "template <class T, class = void, int = 0> struct PL { static constexpr int v = 0; };\n"
    "template <class T, typename E4<typename T::X, 4>::type N> struct PL<T, void, N> { static constexpr int v = 1;\n#ifdef PROOF\n " + CHK_X + "\n#endif\n};\n"
    "static_assert(PL<n::S>::v == 1, \"selected\");\n")
C['head_no_literal'] = ("template <class> struct E1 { using type = int; };\n"
    "template <class T, class = void, int = 0> struct PL { static constexpr int v = 0; };\n"
    "template <class T, typename E1<typename T::X>::type N> struct PL<T, void, N> { static constexpr int v = 1;\n#ifdef PROOF\n " + CHK_X + "\n#endif\n};\n"
    "static_assert(PL<n::S>::v == 1, \"selected\");\n")
def cc(path, *defs):
    r = subprocess.run([CLANG, '-std=c++20', '-fsyntax-only', *[f'-D{d}' for d in defs], path], capture_output=True, text=True)
    return r.returncode == 0, [l.replace(OUT + '/', '') for l in r.stderr.splitlines() if 'error' in l][:1]
H = {}
H['folded_control_plain'] = r'''namespace n { struct S {}; }
template <class T, class U = void> struct PC { static constexpr int v = 0; };
template <class T> struct PC<const T, n::S> { static constexpr int v = 1; };
static_assert(PC<const int, n::S>::v == 1, "selected");
'''
H['folded_deduced_bitint'] = r'''namespace n { struct S {}; }
template <class T, class U = void> struct PC { static constexpr int v = 0; };
template <class T> struct PC<const T, n::S> { static constexpr int v = 1; };
static_assert(PC<const _BitInt(8), n::S>::v == 1, "selected");
'''
H['folded_deduced_vector'] = r'''namespace n { struct S {}; }
typedef float v4 __attribute__((vector_size(16)));
template <class T, class U = void> struct PC { static constexpr int v = 0; };
template <class T> struct PC<const T, n::S> { static constexpr int v = 1; };
static_assert(PC<const v4, n::S>::v == 1, "selected");
'''
H['swap_direct_pre'] = r'''struct Base0 {};
#ifdef PROOF
#define R1 char
#define R2 long
#else
#define R1 int
#define R2 int
#endif
template <class T> T mk();
template <class...> using void_t = void;
namespace n1 { struct A : Base0 {}; R1 f(Base0); }
namespace n2 { struct B : Base0 {}; R2 f(Base0); }

template <class T, class = void> struct PP { static constexpr int v = 0; };
template <class T> struct PP<T, void_t<decltype(f(mk<T>()))>> { static constexpr int v = 1;
#ifdef PROOF
  static_assert(sizeof(decltype(f(mk<T>()))) == (__is_same(T, n1::A) ? sizeof(R1) : sizeof(R2)), "A's f is n1::f, B's is n2::f");
#endif
};
static_assert(PP<n1::A>::v + PP<n2::B>::v == 2, "selected");
'''
H['swap_direct_post'] = r'''struct Base0 {};
#ifdef PROOF
#define R1 char
#define R2 long
#else
#define R1 int
#define R2 int
#endif
template <class T> T mk();
template <class...> using void_t = void;
namespace n1 { struct B : Base0 {}; R1 f(Base0); }
namespace n2 { struct A : Base0 {}; R2 f(Base0); }

template <class T, class = void> struct PP { static constexpr int v = 0; };
template <class T> struct PP<T, void_t<decltype(f(mk<T>()))>> { static constexpr int v = 1;
#ifdef PROOF
  static_assert(sizeof(decltype(f(mk<T>()))) == (__is_same(T, n2::A) ? sizeof(R1) : sizeof(R2)), "A's f is n1::f, B's is n2::f");
#endif
};
static_assert(PP<n2::A>::v + PP<n1::B>::v == 2, "selected");
'''
lines = []; bad = 0
for name, body in C.items():
    p = os.path.join(OUT, name + '.cpp'); open(p, 'w').write(HEAD + body)
    pre, _ = cc(p); post, _ = cc(p, 'B'); ctl, _ = cc(p, 'n=m')
    ppre, _ = cc(p, 'PROOF'); ppost, why = cc(p, 'PROOF', 'B')
    ok = pre and post and ctl and ppre and not ppost and any('static assertion failed' in w for w in why)
    bad += not ok
    lines.append(f"{name:34s} pre={pre} post={post} control={ctl} proof_pre={ppre} proof_post_fires={not ppost} -> {'MEANING CHANGED' if ok else 'NOT PROVED'}")
    lines += [f"    {w}" for w in why]
for name, text in H.items():
    open(os.path.join(OUT, name + '.cpp'), 'w').write(text)
for name in ['folded_control_plain', 'folded_deduced_bitint', 'folded_deduced_vector']:
    p = os.path.join(OUT, name + '.cpp')
    pre, e1 = cc(p); ctl, e2 = cc(p, 'n=m')
    bad += not (pre and ctl)
    lines.append(f"{name:34s} pre={pre} control={ctl} -> {'COMPILES' if pre and ctl else 'FAILS'}")
    lines += [f"    {w}" for w in e1 + e2]
a, b = os.path.join(OUT, 'swap_direct_pre.cpp'), os.path.join(OUT, 'swap_direct_post.cpp')
pre, _ = cc(a); post, _ = cc(b); ppre, _ = cc(a, 'PROOF'); ppost, why = cc(b, 'PROOF')
ok = pre and post and ppre and not ppost and any('static assertion failed' in w for w in why)
bad += not ok
lines.append(f"{'swap_direct':34s} pre={pre} post={post} proof_pre={ppre} proof_post_fires={not ppost} -> {'MEANING CHANGED' if ok else 'NOT PROVED'}")
lines += [f"    {w}" for w in why]
lines.append(f"{len(C) + 4} cases, {bad} not proved")
open(os.path.join(OUT, 'proofs.txt'), 'w').write('\n'.join(lines) + '\n')
print('\n'.join(lines))
raise SystemExit(1 if bad else 0)
