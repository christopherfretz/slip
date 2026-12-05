#!/usr/bin/env python3
# Design 267r2: clang-19 proofs. Writes <case>_pre.cpp, <case>_post.cpp, <case>_ctl.cpp
# into the directory given as argv[1] and checks, for each case:
#   pre, post and ctl compile; -DPROOF passes on pre and ctl and fires on post.
# post: class A is declared in n2 instead of n1 (Slip rule: n2::A is n1::A).
# ctl:  namespace n1 is renamed m1 (Slip rule: m1 is n1); every binding is kept.
# swap cases: post exchanges A and B between n1 and n2 (rules: n2::A is n1::A, n1::B is n2::B).
import os, subprocess, sys
OUT = sys.argv[1]
CLANG = '/usr/bin/clang++-19'
HEAD = '''struct Base0 {};
#ifdef PROOF
#define R1 char
#define R2 long
#else
#define R1 int
#define R2 int
#endif
template <class T> T mk();
template <class...> using void_t = void;
template <class...> struct L {};
namespace n1 { @A1@struct D : Base0 {}; R1 f(Base0); }
namespace n2 { @A2@struct C : Base0 {}; R2 f(Base0); }
'''
SWAP_HEAD = '''struct Base0 {};
#ifdef PROOF
#define R1 char
#define R2 long
#else
#define R1 int
#define R2 int
#endif
template <class T> T mk();
template <class...> using void_t = void;
namespace n1 { struct @X1@ : Base0 {}; R1 f(Base0); }
namespace n2 { struct @X2@ : Base0 {}; R2 f(Base0); }
'''
PP = ('template <class T, class = void> struct PP { static constexpr int v = 0; };\n'
      'template <class T> struct PP<T, %s> { static constexpr int v = 1; };\n'
      'static_assert(PP<NA::A>::v + PP<n1::D>::v + PP<n2::C>::v == 3, "selected");\n')
def proof(e): return '#ifdef PROOF\nstatic_assert(%s, "A\'s f is n1::f");\n#endif\n' % e
R = 'template <class T> using R = decltype(f(mk<T>()));\n'
C = {}  # name -> (std, body); NA is the namespace of A
C['move_alias'] = ('c++17', R + PP % 'void_t<R<T>>' + proof('sizeof(R<NA::A>) == sizeof(R1)'))
C['move_alias_nested'] = ('c++17', R + 'template <class T> using RR = R<T>;\n' + PP % 'void_t<RR<T>>'
                          + proof('sizeof(RR<NA::A>) == sizeof(R1)'))
C['move_alias_shared'] = ('c++17', R + PP % 'void_t<R<T>>'
    + 'template <class T, class = void> struct QQ { static constexpr int v = 0; };\n'
      'template <class T> struct QQ<T, void_t<R<T> *>> { static constexpr int v = 1; };\n'
      'static_assert(QQ<NA::A>::v + QQ<n1::D>::v + QQ<n2::C>::v == 3, "selected");\n'
    + proof('sizeof(R<NA::A>) == sizeof(R1)'))
C['move_alias_head_nttp'] = ('c++17', R
    + 'template <class T, auto = nullptr> struct PH { static constexpr int v = 0; };\n'
      'template <class T, R<T> *P> struct PH<T *, P> { static constexpr int v = 1; };\n'
      'static_assert(PH<NA::A *, (R1 *)nullptr>::v == 1, "selected: A\'s f is n1::f");\n'
      'static_assert(PH<n2::C *, (R2 *)nullptr>::v == 1, "selected");\n')
C['move_member_alias'] = ('c++17',
      'template <class W> struct Tr { template <class V> using Q = decltype(f(mk<V>())); };\n'
    + PP % 'void_t<Tr<int>::Q<T>>' + proof('sizeof(Tr<int>::Q<NA::A>) == sizeof(R1)'))
C['move_alias_pack'] = ('c++17',
      'template <class... U> using RP = void_t<decltype(f(mk<U>()))...>;\n'
      'template <class T, class = void> struct PV { static constexpr int v = 0; };\n'
      'template <class... Ts> struct PV<L<Ts...>, RP<Ts...>> { static constexpr int v = 1; };\n'
      'static_assert(PV<L<NA::A, n2::C>>::v + PV<L<n1::D>>::v == 2, "selected");\n'
      '#ifdef PROOF\ntemplate <class... U> using RS = L<decltype(f(mk<U>()))...>;\n'
      'static_assert(__is_same(RS<NA::A, n2::C>, L<R1, R2>), "A\'s f is n1::f");\n#endif\n')
DD = 'template <class U, class V = decltype(f(mk<U>()))> struct DD { using type = V; };\n'
C['move_default_in_match'] = ('c++17', DD + PP % 'void_t<typename DD<T>::type>'
                              + proof('sizeof(DD<NA::A>::type) == sizeof(R1)'))
C['move_alias_default_in_match'] = ('c++17',
      'template <class U, class V = decltype(f(mk<U>()))> using ED = void_t<V>;\n' + PP % 'ED<T>'
    + '#ifdef PROOF\ntemplate <class U, class V = decltype(f(mk<U>()))> using EP = V;\n'
      'static_assert(sizeof(EP<NA::A>) == sizeof(R1), "A\'s f is n1::f");\n#endif\n')
CF = 'template <class T> concept CF = requires { f(mk<T>()); };\n'
PPC = ('template <class T, class = void> struct PP { static constexpr int v = 0; };\n'
       '%s struct PP<T, void> { static constexpr int v = 1; };\n'
       'static_assert(PP<NA::A>::v + PP<n1::D>::v + PP<n2::C>::v == 3, "selected");\n')
C['move_concept_in_match'] = ('c++20', CF + PPC % 'template <CF T>' + proof('sizeof(f(mk<NA::A>())) == sizeof(R1)'))
C['move_requires_in_match'] = ('c++20', PPC % 'template <class T> requires requires { f(mk<T>()); }'
                               + proof('sizeof(f(mk<NA::A>())) == sizeof(R1)'))
USES = '%s<NA::A> a; %s<n1::D> d; %s<n2::C> c;\n'
C['move_plain'] = ('c++17', R + USES % ('R', 'R', 'R') + proof('sizeof(R<NA::A>) == sizeof(R1)'))
C['move_plain_alias_of_alias'] = ('c++17', R + 'template <class T> using RR = R<T>;\n' + USES % ('RR', 'RR', 'RR')
                                  + proof('sizeof(RR<NA::A>) == sizeof(R1)'))
C['move_plain_fn_template'] = ('c++17', R + 'template <class T> constexpr int g() { return sizeof(R<T>); }\n'
      'int x = g<NA::A>() + g<n1::D>() + g<n2::C>();\n' + proof('g<NA::A>() == sizeof(R1)'))
C['move_plain_class_member'] = ('c++17', R + 'template <class T> struct W { R<T> m; };\n' + USES % ('W', 'W', 'W')
      + proof('sizeof(W<NA::A>) == sizeof(R1)'))
C['move_plain_member_alias'] = ('c++17',
      'template <class W> struct Tr { template <class V> using Q = decltype(f(mk<V>())); };\n'
      'Tr<int>::Q<NA::A> a; Tr<int>::Q<n1::D> d; Tr<int>::Q<n2::C> c;\n'
      + proof('sizeof(Tr<int>::Q<NA::A>) == sizeof(R1)'))
C['move_default_plain'] = ('c++17', DD + USES % ('DD', 'DD', 'DD') + proof('sizeof(DD<NA::A>::type) == sizeof(R1)'))
C['move_var_default_plain'] = ('c++17',
      'template <class U, class V = decltype(f(mk<U>()))> constexpr int VT = sizeof(V);\n'
      'int x = VT<NA::A> + VT<n1::D> + VT<n2::C>;\n' + proof('VT<NA::A> == sizeof(R1)'))
C['move_concept_plain'] = ('c++20', CF + 'template <CF T> struct W {};\n' + USES % ('W', 'W', 'W')
                           + proof('sizeof(f(mk<NA::A>())) == sizeof(R1)'))
C['move_requires_fn_plain'] = ('c++20',
      'template <class T> requires requires { f(mk<T>()); } constexpr int h() { return 1; }\n'
      'int x = h<NA::A>() + h<n1::D>() + h<n2::C>();\n' + proof('sizeof(f(mk<NA::A>())) == sizeof(R1)'))
# swap shapes (two classes exchange namespaces): body uses NA (A's namespace) and NB (B's)
S = {}
S['swap_alias'] = ('c++17', R
    + 'template <class T, class = void> struct PP { static constexpr int v = 0; };\n'
      'template <class T> struct PP<T, void_t<R<T>>> { static constexpr int v = 1; };\n'
      'static_assert(PP<NA::A>::v + PP<NB::B>::v == 2, "selected");\n'
    + proof('sizeof(R<NA::A>) == sizeof(R1) && sizeof(R<NB::B>) == sizeof(R2)'))
S['swap_plain'] = ('c++17', R + 'R<NA::A> a; R<NB::B> b;\n'
    + proof('sizeof(R<NA::A>) == sizeof(R1) && sizeof(R<NB::B>) == sizeof(R2)'))
S['swap_default_plain'] = ('c++17', DD + 'DD<NA::A> a; DD<NB::B> b;\n'
    + proof('sizeof(DD<NA::A>::type) == sizeof(R1) && sizeof(DD<NB::B>::type) == sizeof(R2)'))

def cc(path, std, *defs):
    r = subprocess.run([CLANG, '-std=' + std, '-fsyntax-only', *['-D' + d for d in defs], path],
                       capture_output=True, text=True)
    return r.returncode == 0, [l for l in r.stderr.splitlines() if 'error' in l][:1]

def emit(name, std, pre, post, ctl):
    res = {}
    for tag, text in (('pre', pre), ('post', post), ('ctl', ctl)):
        p = os.path.join(OUT, f'{name}_{tag}.cpp')
        with open(p, 'w') as fh: fh.write(text)
        res[tag] = cc(p, std)
        res[tag + '_proof'] = cc(p, std, 'PROOF')
    ok = (res['pre'][0] and res['post'][0] and res['ctl'][0] and res['pre_proof'][0]
          and res['ctl_proof'][0] and not res['post_proof'][0])
    print(f"{name:30s} {std} pre={res['pre'][0]} post={res['post'][0]} ctl={res['ctl'][0]} "
          f"proof_pre={res['pre_proof'][0]} proof_ctl={res['ctl_proof'][0]} "
          f"proof_post_fires={not res['post_proof'][0]} -> {'MEANING CHANGED' if ok else 'CHECK'}")
    for k in ('pre', 'post', 'ctl', 'pre_proof', 'ctl_proof'):
        if not res[k][0]: print('    ', k, res[k][1])
    if not res['post_proof'][0]: print('     proof:', res['post_proof'][1])
    return ok

bad = 0
A = 'struct A : Base0 {}; '
for name, (std, body) in C.items():
    pre = HEAD.replace('@A1@', A).replace('@A2@', '') + body.replace('NA', 'n1')
    post = HEAD.replace('@A1@', '').replace('@A2@', A) + body.replace('NA', 'n2')
    ctl = pre.replace('n1', 'm1')
    bad += not emit(name, std, pre, post, ctl)
for name, (std, body) in S.items():
    pre = SWAP_HEAD.replace('@X1@', 'A').replace('@X2@', 'B') + body.replace('NA', 'n1').replace('NB', 'n2')
    post = SWAP_HEAD.replace('@X1@', 'B').replace('@X2@', 'A') + body.replace('NA', 'n2').replace('NB', 'n1')
    ctl = pre.replace('n1', 'm1')
    bad += not emit(name, std, pre, post, ctl)
sys.exit(1 if bad else 0)
