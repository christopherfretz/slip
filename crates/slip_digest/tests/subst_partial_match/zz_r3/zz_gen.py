#!/usr/bin/env python3
# Re-check 3 of WP-267: WA-hunt probes. Same scheme as 267r2-cxx/prove.py:
# post moves A from n1 to n2 (rule n2::A is n1::A); ctl renames n1 to m1.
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
namespace n1 { @A1@struct D : Base0 {}; R1 f(Base0); R1 operator+(Base0, int); R1 operator,(Base0, int); R1 operator-(Base0); R1 operator~(Base0); }
namespace n2 { @A2@struct C : Base0 {}; R2 f(Base0); R2 operator+(Base0, int); R2 operator,(Base0, int); R2 operator-(Base0); R2 operator~(Base0); }
'''
PP = ('template <class T, class = void> struct PP { static constexpr int v = 0; };\n'
      'template <class T> struct PP<T, %s> { static constexpr int v = 1; };\n'
      'static_assert(PP<NA::A>::v + PP<n1::D>::v + PP<n2::C>::v == 3, "selected");\n')
def proof(e): return '#ifdef PROOF\nstatic_assert(%s, "A\'s binding is n1\'s");\n#endif\n' % e
C = {}
for op, ex in (('plus', 'mk<T>() + 0'), ('comma', '(mk<T>(), 0)'), ('neg', '-mk<T>()'), ('compl', '~mk<T>()')):
    exA = ex.replace('T', 'NA::A')
    C[f'zz_op_{op}_alias'] = ('c++17', f'template <class T> using R = decltype({ex});\n' + PP % 'void_t<R<T>>'
                              + proof(f'sizeof(R<NA::A>) == sizeof(R1)'))
    C[f'zz_op_{op}_direct'] = ('c++17', PP % f'void_t<decltype({ex})>' + proof(f'sizeof(decltype({exA})) == sizeof(R1)'))
R = 'template <class T> using R = decltype(f(mk<T>()));\n'
C['zz_var_partial_alias'] = ('c++17', R
    + 'template <class T, class = void> constexpr int pv = 0;\n'
      'template <class T> constexpr int pv<T, void_t<R<T>>> = 1;\n'
      'static_assert(pv<NA::A> + pv<n1::D> + pv<n2::C> == 3, "selected");\n'
    + proof('sizeof(R<NA::A>) == sizeof(R1)'))
C['zz_var_partial_direct'] = ('c++17',
      'template <class T, class = void> constexpr int pv = 0;\n'
      'template <class T> constexpr int pv<T, void_t<decltype(f(mk<T>()))>> = 1;\n'
      'static_assert(pv<NA::A> + pv<n1::D> + pv<n2::C> == 3, "selected");\n'
    + proof('sizeof(f(mk<NA::A>())) == sizeof(R1)'))
C['zz_alias_in_nested_id'] = ('c++17', R + PP % 'void_t<L<R<T>>>' + proof('sizeof(R<NA::A>) == sizeof(R1)'))
C['zz_alias_as_match_arg'] = ('c++17', R
    + 'template <class T, class = R1> struct PQ { static constexpr int v = 0; };\n'
      'template <class T> struct PQ<T, R<T>> { static constexpr int v = 1; };\n'
      'static_assert(PQ<NA::A>::v + PQ<n1::D>::v == 2, "selected");\n')
C['zz_default_op_in_match'] = ('c++17',
      'template <class U, class V = decltype(mk<U>() + 0)> struct DD { using type = void; using v = V; };\n'
    + PP % 'typename DD<T>::type' + proof('sizeof(DD<NA::A>::v) == sizeof(R1)'))
C['zz_constrained_partial_sizeof'] = ('c++20',
      'template <class T, class = void> struct PP { static constexpr int v = 0; };\n'
      'template <class T> requires (sizeof(decltype(mk<T>() + 0)) == sizeof(R1)) struct PP<T, void> { static constexpr int v = 1; };\n'
      'static_assert(PP<NA::A>::v + PP<n1::D>::v == 2, "selected");\n')
C['zz_alias_of_alias_op'] = ('c++17',
      'template <class T> using R0 = decltype(mk<T>() + 0);\n'
      'template <class T> using R = R0<T>;\n' + PP % 'void_t<R<T>>' + proof('sizeof(R<NA::A>) == sizeof(R1)'))
C['zz_alias_nttp_sizeof'] = ('c++17',
      'template <int> struct I {};\n'
      'template <class T> using R = I<sizeof(f(mk<T>()))>;\n' + PP % 'void_t<R<T>>' + proof('sizeof(f(mk<NA::A>())) == sizeof(R1)'))

C['zz_class_member_type_in_match'] = ('c++17',
      'template <class T> struct W { using type = decltype(f(mk<T>())); };\n'
    + PP % 'void_t<typename W<T>::type>' + proof('sizeof(W<NA::A>::type) == sizeof(R1)'))
C['zz_class_static_in_match'] = ('c++17',
      'template <int> struct I {};\n'
      'template <class T> struct W { static constexpr int v = sizeof(f(mk<T>())); };\n'
    + PP % 'void_t<I<W<T>::v>>' + proof('W<NA::A>::v == sizeof(R1)'))
C['zz_fn_sig_in_match'] = ('c++17',
      'template <class T> auto g() -> decltype(f(mk<T>()));\n'
    + PP % 'void_t<decltype(g<T>())>' + proof('sizeof(g<NA::A>()) == sizeof(R1)'))
C['zz_var_template_in_match'] = ('c++17',
      'template <int> struct I {};\n'
      'template <class T> constexpr int vs = sizeof(f(mk<T>()));\n'
    + PP % 'void_t<I<vs<T>>>' + proof('vs<NA::A> == sizeof(R1)'))
C['zz_fn_body_auto_in_match'] = ('c++17',
      'template <class T> auto h() { return f(mk<T>()); }\n'
    + PP % 'void_t<decltype(h<T>())>' + proof('sizeof(h<NA::A>()) == sizeof(R1)'))

def cc(path, std, *defs):
    r = subprocess.run([CLANG, '-std=' + std, '-fsyntax-only', *['-D' + d for d in defs], path], capture_output=True, text=True)
    return r.returncode == 0, [l for l in r.stderr.splitlines() if 'error' in l][:1]

bad = 0
A = 'struct A : Base0 {}; '
for name, (std, body) in C.items():
    pre = HEAD.replace('@A1@', A).replace('@A2@', '') + body.replace('NA', 'n1')
    post = HEAD.replace('@A1@', '').replace('@A2@', A) + body.replace('NA', 'n2')
    ctl = pre.replace('n1', 'm1')
    res = {}
    for tag, text in (('pre', pre), ('post', post), ('ctl', ctl)):
        p = os.path.join(OUT, f'{name}_{tag}.cpp')
        open(p, 'w').write(text)
        res[tag] = cc(p, std); res[tag + 'P'] = cc(p, std, 'PROOF')
    ok = res['pre'][0] and res['post'][0] and res['ctl'][0] and res['preP'][0] and res['ctlP'][0] and not res['postP'][0]
    print(f"{name:32s} {std} pre={res['pre'][0]} post={res['post'][0]} ctl={res['ctl'][0]} proofpre={res['preP'][0]} proofctl={res['ctlP'][0]} postfires={not res['postP'][0]} -> {'MEANING CHANGED' if ok else 'CHECK'} {res['postP'][1]}")
    for k in ('pre','post','ctl','preP','ctlP'):
        if not res[k][0]: print('    ', k, res[k][1])
