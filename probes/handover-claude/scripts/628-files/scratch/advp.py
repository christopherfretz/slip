# usage: adv.py <slip> <out> <n> ; a DETERMINATE declaration whose bound/type/argument/alignment depends on the text
import sys,os
sys.path.insert(0,'$NOTES/628-files')
import probe as P
from concurrent.futures import ThreadPoolExecutor
P.C.clear(); one=P.one
S='TX(detail::k)'; L=f'sizeof({S})'; CH=f"({S}[0] == 'd')"
H='''#define TX(e) ((void)(e), #e)
template <unsigned long N> struct A { static constexpr unsigned long v = N; };
template <unsigned long N> A<N> len(const char (&)[N]) noexcept;
constexpr unsigned long tl(const char *s) { unsigned long n = 0; while (s[n]) ++n; return n; }
constexpr int cx(int v, const char *s) { return s[0] == 'd' ? v : v + 5; }
template <class T> struct RR { using type = T; };
template <class T> struct RR<T &> { using type = T; };
template <bool B, class T> struct EI {};
template <class T> struct EI<true, T> { using type = T; };
'''
def c(n,decl,test,ns=''): 
    # at namespace scope, in main, in a member function, in a template, in a generic lambda
    one(n+'.ns',H+ns+f'{decl}\nint main() {{ return ({test}) ? 0 : 5; }}')
    one(n+'.fn',H+ns+f'int main() {{ {decl} return ({test}) ? 0 : 5; }}')
    one(n+'.mem',H+ns+f'struct M {{ int g() {{ {decl} return ({test}) ? 0 : 5; }} }};\nint main() {{ return M{{}}.g(); }}')
    one(n+'.tm',H+ns+f'template <class T> int g(T) {{ {decl} return ({test}) ? 0 : 5; }}\nint main() {{ return g(0); }}')
H+='''#define PC(e) pc((e), #e)
#define PT(e) pt((e), #e)
#define P0(e) p0((e), #e)
constexpr int pc(int v, const char *s) { return s[0] == 'd' ? 10 * v : 20; }
constexpr int pt(int, const char *s) { int n = 1; while (*s++) ++n; return n; }
constexpr int p0(int v, const char *) { return 10 * v; }
'''
if os.environ.get('FAM')=='ptr': B={'pc':('PC(detail::k)','10'),'pt':('PT(detail::k)','10'),'ctl':('P0(detail::k)','10')}
else: B={'len':(L,'10'),'chr':(f"({S}[0] == 'd' ? 10 : 20)",'10'),'cxf':(f'cx(10, {S})','10'),'tl':(f'tl({S}) + 1','10'),'typ':(f'decltype(len({S}))::v','10'),
 'dts':(f'sizeof(RR<decltype({S})>::type)','10'),'dtr':(f'sizeof(decltype({S}))','10')}
for b,(e,v) in B.items():
    c('bound_'+b,f'char z[{e}];',f'sizeof z == {v}')
    c('targ_'+b,f'A<{e}> z;',f'z.v == {v}')
    c('alias_'+b,f'using Z = A<{e}>;',f'Z::v == {v}')
    c('decl_'+b,f'decltype(A<{e}>{{}}) z;',f'z.v == {v}')
    c('aln_'+b,f'alignas(({e}) == {v} ? 8 : 32) char z;',f'__alignof__(z) == 8')
    one('noex_'+b+'.ns',H+f'void z() noexcept(({e}) == {v}) {{}}\nint main() {{ return noexcept(z()) ? 0 : 5; }}')
    one('noexm_'+b+'.mem',H+f'struct M {{ void z() noexcept(({e}) == {v}) {{}} }};\nint main() {{ return noexcept(M{{}}.z()) ? 0 : 5; }}')
    one('noext_'+b+'.tm',H+f'template <class T> void z(T) noexcept(({e}) == {v}) {{}}\nint main() {{ return noexcept(z(0)) ? 0 : 5; }}')
    one('trail_'+b+'.ns',H+f'auto z() -> A<{e}> {{ return {{}}; }}\nint main() {{ return z().v == {v} ? 0 : 5; }}')
    one('trailt_'+b+'.tm',H+f'template <class T> auto z(T) -> A<{e}> {{ return {{}}; }}\nint main() {{ return z(0).v == {v} ? 0 : 5; }}')
    one('alcls_'+b+'.ns',H+f'struct alignas(({e}) == {v} ? 8 : 32) Z {{ char c; }};\nint main() {{ return alignof(Z) == 8 ? 0 : 5; }}')
    one('sfin_'+b+'.tm',H+f'template <class T> typename EI<({e}) == {v}, int>::type z(T) {{ return 0; }}\nint z(...) {{ return 5; }}\nint main() {{ return z(0); }}')
    one('dftarg_'+b+'.tm',H+f'template <unsigned long N = {e}> int z() {{ return N == {v} ? 0 : 5; }}\nint main() {{ return z(); }}')
if os.environ.get('FAM')=='ptr': P.C={k:v for k,v in P.C.items()}
c('dt_plain',f'using Z = decltype({S});','sizeof(Z) == 10')
c('dt_len',f'using Z = decltype(len({S}));','Z::v == 10')
c('dt_var',f'decltype(len({S})) z;','z.v == 10',)
c('dt_auto',f'auto z = decltype(len({S})){{}};','z.v == 10')
c('nx_nest',f'constexpr bool z = noexcept(len({S}));','z')
one('trail_dt.ns',H+f'auto z() -> decltype(len({S})) {{ return {{}}; }}\nint main() {{ return z().v == 10 ? 0 : 5; }}')
one('trail_dt.tm',H+f'template <class T> auto z(T) -> decltype(len({S})) {{ return {{}}; }}\nint main() {{ return z(0).v == 10 ? 0 : 5; }}')
one('trail_ref.ns',H+f'auto z() -> decltype({S}) {{ return "123456789"; }}\nint main() {{ return sizeof(z()) == 10 ? 0 : 5; }}')
one('nx_ov.ns',H+f'int o(const char (&)[10]) noexcept; template <class T> int o(const T &);\nvoid z() noexcept(noexcept(o({S}))) {{}}\nint main() {{ return noexcept(z()) ? 0 : 5; }}')
one('nx_ov.tm',H+f'int o(const char (&)[10]) noexcept; template <class T> int o(const T &);\ntemplate <class T> void z(T) noexcept(noexcept(o({S}))) {{}}\nint main() {{ return noexcept(z(0)) ? 0 : 5; }}')
one('dt_ov.ns',H+f'char o(const char (&)[10]); template <class T> int o(const T &);\ndecltype(o({S})) z;\nint main() {{ return sizeof z == 1 ? 0 : 5; }}')
one('dt_ov.fn',H+f'char o(const char (&)[10]); template <class T> int o(const T &);\nint main() {{ decltype(o({S})) z; return sizeof z == 1 ? 0 : 5; }}')
one('szexpr.fn',H+f'char o(const char (&)[10]); template <class T> int o(const T &);\nint main() {{ return sizeof(o({S})) == 1 ? 0 : 5; }}')
one('szexpr.ns',H+f'char o(const char (&)[10]); template <class T> int o(const T &);\nint z = sizeof(o({S}));\nint main() {{ return z == 1 ? 0 : 5; }}')
one('nxexpr.fn',H+f'int o(const char (&)[10]) noexcept; template <class T> int o(const T &);\nint main() {{ return noexcept(o({S})) ? 0 : 5; }}')
one('gtarg.fn',H+f'template <unsigned long N> int g() {{ return N == 10 ? 0 : 5; }}\nint main() {{ return g<{L}>(); }}')
one('vtarg.fn',H+f'template <unsigned long N> int vt = N == 10 ? 0 : 5;\nint main() {{ return vt<{L}>; }}')
one('lam.fn',H+f'int main() {{ return [] {{ char z[{L}]; return sizeof z == 10 ? 0 : 5; }}(); }}')
one('glam.fn',H+f'int main() {{ return [](auto) {{ decltype(len({S})) z; return z.v == 10 ? 0 : 5; }}(0); }}')
one('param.ns',H+f'int g(A<{L}> *p, char (*q)[{L}]) {{ return sizeof *q == 10 ? 0 : 5; }}\nint main() {{ return g(nullptr, nullptr); }}')
one('typeid.fn',f'#include <typeinfo>\n'+H+f'int main() {{ return typeid(len({S})) == typeid(A<10>) ? 0 : 5; }}')
one('base.ns',H+f'struct Z : A<{L}> {{}};\nint main() {{ return Z::v == 10 ? 0 : 5; }}')
one('enumb.ns',H+f'char o(const char (&)[10]); template <class T> int o(const T &);\nenum Z : decltype(o({S})) {{ q }};\nint main() {{ return sizeof(Z) == 1 ? 0 : 5; }}')
one('field.ns',H+f'struct Z {{ char c[{L}]; }};\nint main() {{ return sizeof(Z) == 10 ? 0 : 5; }}')
one('newb.fn',H+f'int main() {{ auto *p = new char[1][{L}]; return sizeof *p == 10 ? 0 : 5; }}')
one('castb.fn',H+f'int main() {{ return sizeof(*(char (*)[{L}])nullptr) == 10 ? 0 : 5; }}')
one('req.fn',H+f'template <class T> concept CC = sizeof(T) == 10;\nint main() {{ return CC<char[{L}]> ? 0 : 5; }}')
one('reqx.tm',H+f'template <class T> int z(T) requires (sizeof(decltype({S})) == 10) {{ return 0; }}\ntemplate <class T> int z(T) {{ return 5; }}\nint main() {{ return z(0); }}')
one('nsdmi.ns',H+f'struct Z {{ int c = decltype(len({S}))::v; }};\nint main() {{ return Z{{}}.c == 10 ? 0 : 5; }}')
one('bitf.ns',H+f'struct Z {{ unsigned c : {L}; }};\nint main() {{ Z z{{}}; z.c = ~0u; return z.c == 1023 ? 0 : 5; }}')
one('enumv.ns',H+f'enum Z {{ q = decltype(len({S}))::v }};\nint main() {{ return q == 10 ? 0 : 5; }}')
one('typeofx.fn',H+f'int main() {{ __typeof__({S}) &z = "123456789"; return sizeof z == 10 ? 0 : 5; }}')
one('ptrdiff.fn',H+f'int main() {{ char (*p)[{L}] = nullptr; return sizeof *p == 10 ? 0 : 5; }}')
one('alltmpl.tm',H+f'template <class T> using Z = A<{L} + sizeof(T) - 1>;\nint main() {{ return Z<char>::v == 10 ? 0 : 5; }}')
one('pspec.tm',H+f'template <unsigned long N> struct Z {{ static constexpr int v = 5; }};\ntemplate <> struct Z<{L}> {{ static constexpr int v = 0; }};\nint main() {{ return Z<10>::v; }}')
# controls: the text changes, the type does not
one('ctl_dt.fn',H+f'int cc(const char *);\nint main() {{ decltype(cc({S})) z = 0; return z; }}')
one('ctl_bound.ns',H+f'char z[sizeof({S}[0]) * 10];\nint main() {{ return sizeof z == 10 ? 0 : 5; }}')
one('ctl_alias.ns',H+f'int cc(const char *);\nusing Z = decltype(cc({S}));\nint main() {{ return Z(0); }}')
if os.environ.get('FAM')=='ptr':
    for k in list(P.C):
        if not k.split('.')[0].endswith(('_pc','_pt','_ctl')): del P.C[k]
if __name__=='__main__':
    os.makedirs(sys.argv[2],exist_ok=True); bad=0
    want=os.environ.get('ONLY','').split()
    T=[(n,s,l) for n in P.C if not want or n in want for s in os.environ.get('STDS','c++20').split(',') for l in (False,True)]
    def go(t):
        n,s,l=t
        try: r=P.go(n,s,l)
        except Exception as e: r='ERR '+repr(e)[:200]
        con=open(f"{sys.argv[2]}/{n}-{s}-{'l' if l else 'o'}/console").read() if r[:3]!='ERR' else ''
        nk='NK' if 'strings of at most' in con else '--'
        v=r.split('run=')[-1].split('/') if 'run=' in r else []
        chg=len(v)==4 and (v[0]!=v[1] or v[2]!=v[3])
        named='console=0' not in r
        bad=len(v)!=4 or 'X' in v or v[0]!='0' or v[2]!='0'
        k='INVALID' if bad else '**SILENT-VALUE**' if chg and not named and nk=='--' else 'told-value' if chg else ('quiet-same' if 'literals=0' not in r and not named and nk=='--' else 'refused' if ' empty ' in r else 'published')
        return f"{k:16} {n:20} {s} {'lad' if l else 'ord'} {nk} {r}"
    with ThreadPoolExecutor(int(sys.argv[3])) as e:
        for l in e.map(go,T): print(l,flush=True)
