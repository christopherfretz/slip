import os, subprocess, sys
OUT = sys.argv[1]
CLANG = '/usr/bin/clang++-19'
HEAD = '''struct Base0 {};
#ifdef PROOF
#define V1 true
#define V2 false
#else
#define V1 true
#define V2 true
#endif
template <class T> constexpr T mk() { return T{}; }
template <class...> using void_t = void;
template <bool> struct I {};
namespace n1 { @A1@struct D : Base0 {}; constexpr bool operator==(Base0, int) { return V1; } }
namespace n2 { @A2@struct C : Base0 {}; constexpr bool operator==(Base0, int) { return V2; } }
'''
PP = ('template <class T, class = void> struct PP { static constexpr int v = 0; };\n'
      'template <class T> struct PP<T, %s> { static constexpr int v = 1; };\n'
      'static_assert(PP<NA::A>::v + PP<n1::D>::v + PP<n2::C>::v == 3, "selected");\n')
C = {}
C['zz_rewritten_ne_direct'] = PP % 'void_t<I<(mk<T>() != 0)>>' + '#ifdef PROOF\nstatic_assert(!(mk<NA::A>() != 0), "n1");\n#endif\n'
C['zz_rewritten_ne_alias'] = 'template <class T> using R = I<(mk<T>() != 0)>;\n' + PP % 'void_t<R<T>>' + '#ifdef PROOF\nstatic_assert(!(mk<NA::A>() != 0), "n1");\n#endif\n'
C['zz_reversed_eq_direct'] = PP % 'void_t<I<(0 == mk<T>())>>' + '#ifdef PROOF\nstatic_assert(0 == mk<NA::A>(), "n1");\n#endif\n'
def cc(p, *d):
    r = subprocess.run([CLANG, '-std=c++20', '-fsyntax-only', *['-D'+x for x in d], p], capture_output=True, text=True)
    return r.returncode == 0, [l for l in r.stderr.splitlines() if 'error' in l][:1]
A = 'struct A : Base0 {}; '
for name, body in C.items():
    pre = HEAD.replace('@A1@', A).replace('@A2@', '') + body.replace('NA', 'n1')
    post = HEAD.replace('@A1@', '').replace('@A2@', A) + body.replace('NA', 'n2')
    ctl = pre.replace('n1', 'm1')
    res = {}
    for tag, text in (('pre', pre), ('post', post), ('ctl', ctl)):
        p = os.path.join(OUT, f'{name}_{tag}.cpp'); open(p, 'w').write(text)
        res[tag] = cc(p); res[tag+'P'] = cc(p, 'PROOF')
    ok = res['pre'][0] and res['post'][0] and res['ctl'][0] and res['preP'][0] and res['ctlP'][0] and not res['postP'][0]
    print(name, 'MEANING CHANGED' if ok else 'CHECK', res)
