# usage: probe.py <slip> <outdir> <threads> [case...]
# Oracle: the string literals of `clang++ -E -P` before and after the published patch.
import os,sys,json,subprocess,shutil,re
from concurrent.futures import ThreadPoolExecutor
SLIP,OUT,N=sys.argv[1],sys.argv[2],int(sys.argv[3])
env=dict(os.environ,SLIP_HARNESS='1')
LOOK="namespace legacy::detail { inline int fixed() { return 0; } }\nusing namespace legacy;\nusing namespace detail;\n"
PRE='''#include "dep/lookup.h"
#define STR(e) #e
#define EX(e) check((e), #e)
namespace legacy::detail {
struct S { int v = 1; };
inline int f(S) { return 1; }
constexpr int k = 1;
}
inline int check(int v, const char *s) { return s[0] == 'd' ? v : v + 5; }
'''
X='detail::f(S{})'
# each case: files (m.cpp plus others), list of units
C={}
def one(n,body,pre=PRE): C[n]=({'m.cpp':pre+body+'\n'},['m.cpp'])
R=f'int main() {{ return EX({X}) - 1; }}'
one('plain',R)
one('indet_elab',f'int main() {{ struct Q *p = nullptr; return EX({X}) - 1 + (p != nullptr); }}')
one('indet_other',f'int g() {{ struct Q *p = nullptr; return EX({X}) - 1 + (p != nullptr); }}\nint main() {{ return EX({X}) - 1 + g(); }}')
one('stmtexpr',f'int main() {{ return ({{ struct L {{ int x; }} l{{EX({X})}}; l.x; }}) - 1; }}')
one('closure_enum',f'enum E {{ a = []{{ return sizeof(STR(detail::k)) > 0 ? 1 : 0; }}() }};\nconst char *q = STR(detail::k);\nint main() {{ return a - 1 + (q[0] == \'d\' ? 0 : 5); }}')
one('static_assert',f'static_assert(detail::k == 1, "x");\n#define SA(e) static_assert(e, #e)\nSA(detail::k == 1);\nint main() {{ return 0; }}')
one('deprecated',f'#define DEP(e) [[deprecated(#e)]]\nDEP(detail::k) int old() {{ return detail::k; }}\nint main() {{ return 0; }}')
one('nodiscard',f'#define ND(e) [[nodiscard(#e)]]\nND(detail::k) int old() {{ return detail::k; }}\nint main() {{ return old() - 1; }}')
one('asmlabel',f'#define AL(e) __asm__(#e)\nextern int zz AL(detail::k);\nint main() {{ return 0; }}')
one('section',f'#define SEC(e) __attribute__((section(#e)))\nSEC(detail::k) int zz = detail::k;\nint main() {{ return zz - 1; }}')
one('annotate',f'#define AN(e) __attribute__((annotate(#e)))\nAN(detail::k) int zz = detail::k;\nint main() {{ return zz - 1; }}')
one('pragma',f'#define MSG(e) _Pragma(#e)\nMSG(message("detail::k"))\nint main() {{ return detail::k - 1; }}')
one('global',f'const char *q = STR({X});\nint main() {{ return EX({X}) - 1; }}')
one('array',f'const char q[] = STR({X});\nint main() {{ return q[0] == \'d\' ? 0 : 5; }}')
one('wide',f'#define W(e) L###e\nint main() {{ const wchar_t *w = W({X}); return w[0] == L\'d\' ? 0 : 5; }}')
one('concat',f'#define P(e) "x" #e "y"\nint main() {{ const char *w = P({X}); return w[1] == \'d\' ? 0 : 5; }}')
one('udl',f'constexpr int operator""_h(const char *s, unsigned long) {{ return s[0] == \'d\' ? 0 : 5; }}\n#define H(e) #e##_h\nint main() {{ return H({X}); }}')
one('vararg',f'#define V(...) check((__VA_ARGS__), #__VA_ARGS__)\nint main() {{ return V({X}) - 1; }}')
one('nested',f'#define IN(e) (e)\nint main() {{ return EX(IN({X})) - 1; }}')
one('nested2',f'#define OUT(e) EX(e)\nint main() {{ return OUT({X}) - 1; }}')
one('twice',f'int main() {{ return EX({X}) + EX({X}) - 2; }}')
one('twodecl',f'int g() {{ return EX({X}) - 1; }}\nint main() {{ return EX({X}) - 1 + g(); }}')
one('lambda',f'int main() {{ return [] {{ return EX({X}); }}() - 1; }}')
one('glambda',f'int main() {{ return [](auto) {{ return EX({X}); }}(0) - 1; }}')
one('tmpl',f'template <class T> int g(T) {{ return EX({X}); }}\nint main() {{ return g(0) - 1; }}')
one('tmpl_uninst',f'template <class T> int g(T) {{ return EX({X}); }}\nint main() {{ return 0; }}')
one('member',f'struct M {{ int g() {{ return EX({X}); }} }};\nint main() {{ return M{{}}.g() - 1; }}')
one('localclass',f'int main() {{ struct M {{ int g() {{ return EX({X}); }} }}; return M{{}}.g() - 1; }}')
one('nsdmi',f'struct M {{ int x = EX({X}); }};\nint main() {{ return M{{}}.x - 1; }}')
one('defarg',f'int g(int v = EX({X})) {{ return v; }}\nint main() {{ return g() - 1; }}')
one('ctorinit',f'struct M {{ int x; M() : x(EX({X})) {{}} }};\nint main() {{ return M{{}}.x - 1; }}')
one('anon',f'namespace {{ int g() {{ return EX({X}); }} }}\nint main() {{ return g() - 1; }}')
one('statics',f'static int g() {{ return EX({X}); }}\nint main() {{ return g() - 1; }}')
one('inmoved',f'namespace legacy {{ int g() {{ return EX({X}); }} }}\nint main() {{ return legacy::g() - 1; }}')
one('inmovedfull',f'namespace legacy {{ int g() {{ return EX(legacy::{X}); }} }}\nint main() {{ return 0; }}')
one('full','int main() { return EX(legacy::detail::f(legacy::detail::S{})) - 1; }')
one('fulldecay','int main() { const char *s = STR(legacy::detail::f); return s[0] == \'l\' ? 0 : 5; }')
one('type',f'#define TN(t) check(int(sizeof(t)), #t)\nint main() {{ return TN(detail::S) - 4; }}')
one('initlist',f'struct E {{ const char *n; int v; }};\n#define ENT(e) {{ #e, e }}\nE t[] = {{ ENT({X}), ENT(detail::k) }};\nint main() {{ return t[0].n[0] == \'d\' ? 0 : 5; }}')
one('sizeof',f'int main() {{ return int(sizeof(STR({X}))) - 15; }}')
one('ifcond',f'int main() {{ if (int r = EX({X}); r != 1) return r; return 0; }}')
one('unusedbranch',f'int main() {{ if constexpr (false) {{ return EX({X}); }} return detail::k - 1; }}')
one('decltype',f'int main() {{ decltype(EX({X})) z = 0; return z; }}')
one('alignasx',f'int main() {{ auto s = STR({X}); auto t = STR({X}); return s[0] == t[0] ? 0 : 5; }}')
HH='#pragma once\n'+PRE+'inline int hdr() { return EX('+X+') - 1; }\n'
C['header3']=({'h.h':HH,'m.cpp':'#include "h.h"\nint u1(); int u2();\nint main() { return hdr() + u1() + u2(); }\n','a.cpp':'#include "h.h"\nint u1() { return hdr(); }\n','b.cpp':'#include "h.h"\nint u2() { return hdr(); }\n'},['m.cpp','a.cpp','b.cpp'])
HS=HH.replace('inline int hdr()','static int hdr()')
C['headerstatic']=({'h.h':HS,'m.cpp':C['header3'][0]['m.cpp'],'a.cpp':C['header3'][0]['a.cpp'],'b.cpp':C['header3'][0]['b.cpp']},['m.cpp','a.cpp','b.cpp'])
C['twofiles']=({'h.h':'#pragma once\n'+PRE,'m.cpp':f'#include "h.h"\nint u1();\nint main() {{ return EX({X}) - 1 + u1(); }}\n','a.cpp':f'#include "h.h"\nint u1() {{ return EX({X}) - 1; }}\n'},['m.cpp','a.cpp'])
C['indet_hdr']=({'h.h':HH.replace('return EX','struct Q *p = nullptr; return EX').replace('- 1; }\n','- 1 + (p != nullptr); }\n'),'m.cpp':'#include "h.h"\nint main() { return hdr(); }\n'},['m.cpp'])
CE='#define CX(e) cx((e), #e)\nconstexpr int cx(int v, const char *s) { return s[0] == \'d\' ? v : v + 5; }\n'
K='CX(detail::k)'
one('c_var',CE+f'constexpr int z = {K};\nint main() {{ return z - 1; }}')
one('c_enum',CE+f'enum E {{ a = {K} }};\nint main() {{ return a - 1; }}')
one('c_bound',CE+f'int z[{K}];\nint main() {{ return int(sizeof z / sizeof z[0]) - 1; }}')
one('c_targ',CE+f'template <int N> struct N1 {{ static constexpr int v = N; }};\nint main() {{ return N1<{K}>::v - 1; }}')
one('c_case',CE+f'int main() {{ switch (1) {{ case {K}: return 0; }} return 5; }}')
one('c_ifc',CE+f'int main() {{ if constexpr ({K} == 1) return 0; else return 5; }}')
one('c_bitfield',CE+f'struct B {{ unsigned x : {K}; }};\nint main() {{ B b{{}}; b.x = ~0u; return int(b.x) - 1; }}')
one('c_alignas',CE+f'struct alignas({K} == 1 ? 8 : 16) B {{ char c; }};\nint main() {{ return int(alignof(B)) - 8; }}')
one('c_noexcept',CE+f'void nn() noexcept({K} == 1) {{}}\nint main() {{ return noexcept(nn()) ? 0 : 5; }}')
one('c_sassert',CE+f'static_assert({K} > 0, "x");\nint main() {{ return 0; }}')
one('u_sizeof',f'int main() {{ return int(sizeof(EX({X}))) - 4; }}')
one('u_noexcept',f'int main() {{ return noexcept(EX({X})) ? 5 : 0; }}')
one('u_auto',f'int main() {{ auto z = EX({X}); return z - 1; }}')
one('u_trail',f'auto tr() -> decltype(EX({X})) {{ return 0; }}\nint main() {{ return tr(); }}')
one('u_nsdecltype',f'decltype(EX({X})) z = 0;\nint main() {{ return z; }}')
one('u_alias',f'using T = decltype(EX({X}));\nint main() {{ return T(0); }}')
one('u_typeid',f'#include <typeinfo>\nint main() {{ return typeid(EX({X})) == typeid(int) ? 0 : 5; }}')
one('s_asm',f'#define AS(e) __asm__("# " #e)\nint main() {{ AS({X}); return detail::k - 1; }}')
one('s_asmtop',f'#define AS(e) __asm__("# " #e)\nAS({X});\nint main() {{ return detail::k - 1; }}')
one('s_statvar',f'int main() {{ static const char *s = STR({X}); return s[0] == \'d\' ? 0 : 5; }}')
one('s_new',f'struct M {{ int x; M(int a) : x(a) {{}} }};\nint main() {{ return (new M(EX({X})))->x - 1; }}')
one('s_expltmpl',f'template <class T> int g(T) {{ return EX({X}); }}\ntemplate int g<int>(int);\nint main() {{ return g(0) - 1; }}')
one('s_spec',f'template <class T> int g(T) {{ return 0; }}\ntemplate <> int g<int>(int) {{ return EX({X}); }}\nint main() {{ return g(0) - 1; }}')
one('s_deptmpl',f'template <class T> int g(T t) {{ return EX(detail::f(detail::S{{}}) + t); }}\nint main() {{ return g(0) - 1; }}')
one('s_vartmpl',f'template <class T> int vt = EX({X});\nint main() {{ return vt<int> - 1; }}')
one('s_friend',f'struct M {{ friend int fr(M) {{ return EX({X}); }} }};\nint main() {{ return fr(M{{}}) - 1; }}')
one('s_catch',f'int main() try {{ return EX({X}) - 1; }} catch (...) {{ return 9; }}')
one('s_label',f'int main() {{ goto l; l: return EX({X}) - 1; }}')
one('s_ternary',f'int main() {{ const char *s = detail::k ? STR({X}) : "x"; return s[0] == \'d\' ? 0 : 5; }}')
one('s_index',f'int main() {{ return STR({X})[0] == \'d\' ? 0 : 5; }}')
one('s_ref',f'int main() {{ const auto &s = STR({X}); return s[0] == \'d\' ? 0 : 5; }}')
one('s_local_ext',f'int main() {{ struct Q; extern int ext(Q *); return EX({X}) - 1; }}')
one('s_unused',f'int main() {{ (void)STR({X}); return detail::k - 1; }}')
one('s_dead',f'inline int dead() {{ struct Q *p = nullptr; return EX({X}) + (p != nullptr); }}\nint main() {{ return detail::k - 1; }}')
one('s_enumfwd',f'int main() {{ enum Z : int; const char *s = STR({X}); return s[0] == \'d\' ? 0 : 5; }}')
one('x_defarg_t',f'template <class T> int g(T, int v = EX({X})) {{ return v; }}\nint main() {{ return g(0) - 1; }}')
one('x_defarg_u',f'template <class T> int g(T, int v = EX({X})) {{ return v; }}\nint main() {{ return g(0, 1) - 1; }}')
one('x_deftarg',CE+f'template <int N = {K}> int g() {{ return N; }}\nint main() {{ return g() - 1; }}')
one('x_requires',CE+f'template <class T> int g(T) requires({K} == 1) {{ return 0; }}\ntemplate <class T> int g(T) {{ return 5; }}\nint main() {{ return g(0); }}')
one('x_concept',CE+f'template <class T> concept CC = {K} == 1;\nint main() {{ return CC<int> ? 0 : 5; }}')
one('x_nsdmi_t',f'template <class T> struct M {{ int x = EX({X}); }};\nint main() {{ return M<int>{{}}.x - 1; }}')
one('x_nsdmi_u',f'template <class T> struct M {{ int x = EX({X}); int y = 0; M(int a) : x(a) {{}} }};\nint main() {{ return M<int>(1).x - 1; }}')
one('x_noexc_t',CE+f'template <class T> int g(T) noexcept({K} == 1) {{ return 0; }}\nint main() {{ return noexcept(g(0)) ? 0 : 5; }}')
one('x_static_mem',f'struct M {{ static int x; }};\nint M::x = EX({X});\nint main() {{ return M::x - 1; }}')
one('x_inline_var',f'struct M {{ inline static int x = EX({X}); }};\nint main() {{ return M::x - 1; }}')
one('x_static_t',f'template <class T> struct M {{ static int x; }};\ntemplate <class T> int M<T>::x = EX({X});\nint main() {{ return M<int>::x - 1; }}')
one('x_conv',f'struct M {{ operator int() const {{ return EX({X}); }} }};\nint main() {{ return M{{}} - 1; }}')
one('x_dtor',f'int gg = 0;\nstruct M {{ ~M() {{ gg = EX({X}); }} }};\nint main() {{ {{ M m; }} return gg - 1; }}')
one('x_for',f'int main() {{ int r = 0; for (int i = EX({X}); i == 6; ++i) r = 5; return r; }}')
one('x_throw',f'int main() {{ try {{ throw EX({X}); }} catch (int e) {{ return e - 1; }} }}')
one('x_lamcap',f'int main() {{ return [v = EX({X})] {{ return v; }}() - 1; }}')
one('x_lamdef',f'int main() {{ return [](int v = EX({X})) {{ return v; }}() - 1; }}')
one('x_lamns',f'auto L = [] {{ return EX({X}); }};\nint main() {{ return L() - 1; }}')
one('x_lamhdr',f'inline auto L = [](auto) {{ return EX({X}); }};\nint main() {{ return L(0) - 1; }}')
one('x_localenum',CE+f'int main() {{ enum {{ q = 1 }}; return EX({X}) - q; }}')
one('x_deptype',f'template <class T> int g(T t) {{ typename T::type z = EX({X}); return z; }}\nstruct TT {{ using type = int; }};\nint main() {{ return g(TT{{}}) - 1; }}')
one('x_partial',f'template <class T, class U> struct PS;\ntemplate <class T> struct PS<T, int> {{ static int g() {{ return EX({X}); }} }};\nint main() {{ return PS<int, int>::g() - 1; }}')
one('x_memtmpl',f'template <class T> struct MT {{ template <class U> int g(U) {{ return EX({X}); }} }};\nint main() {{ return MT<int>{{}}.g(0) - 1; }}')
one('x_enumdep',f'enum class Later : int;\nint main() {{ return EX({X}) - 1; }}\nenum class Later : int {{ a }};')
one('x_overl',f'int ov(int, const char *s) {{ return s[0] == \'d\' ? 0 : 5; }}\nint ov(long, const char *) {{ return 9; }}\n#define OV(e) ov((e), #e)\nint main() {{ return OV({X}); }}')
one('x_two_macros',f'#define BOTH(a, b) (check((a), #a) + check((b), #b))\nint main() {{ return BOTH({X}, detail::k) - 2; }}')
one('x_discard',f'template <class...> using void_t = void;\ntemplate <class T> T &&dv();\nstruct Agg {{ using X = Agg; }};\ntemplate <class T, class = void> struct P {{ static constexpr int v = 0; }};\ntemplate <class T> struct P<T, void_t<decltype(dv<T *>()->~X())>> {{ static constexpr int v = 1; }};\nint main() {{ return EX({X}) - 1 + P<int>::v; }}')
one('ctl_indet',f'int main() {{ struct Q *p = nullptr; return {X} - 1 + (p != nullptr); }}')
for q,e in (('n','EX({X})'),('m','{X}')):
    e=e.replace('{X}',X)
    one(q+'_cast',f'int main() {{ return {e} - 1 + ((struct Q *)0 != 0); }}')
    one(q+'_if',f'int main() {{ if (struct Q *p = nullptr) return 9; return {e} - 1; }}')
    one(q+'_function',f'int main() {{ void g(struct P *); return {e} - 1; }}')
E='EX({X})'.replace('{X}',X)
for w,o,i in (('file','struct Q;\n',''),('block','','struct Q; ')):
    one(f'd_{w}_cast',o+f'int main() {{ {i}return {E} - 1 + ((struct Q *)0 != 0); }}')
    one(f'd_{w}_var',o+f'int main() {{ {i}struct Q *p = nullptr; return {E} - 1 + (p != nullptr); }}')
LIT=re.compile(r'(?:u8|[LuU])?"(?:[^"\\\n]|\\.)*"')
def lits(d,u,std):
    r=subprocess.run(['clang++-19','-std='+std,'-E','-P',u],cwd=d,capture_output=True,text=True)
    return LIT.findall(r.stdout)
def go(name,std,lad):
    files,units=C[name]
    d=f'{OUT}/{name}-{std}-{"l" if lad else "o"}'
    shutil.rmtree(d,ignore_errors=True); s=d+'/src'; os.makedirs(s+'/dep')
    open(s+'/dep/lookup.h','w').write(LOOK)
    for f,t in files.items(): open(f'{s}/{f}','w').write(t)
    json.dump([{'directory':s,'file':u,'arguments':['clang++','-std='+std,'-c',u]} for u in units],open(s+'/compile_commands.json','w'))
    a=[SLIP,'migrate','run','--from','legacy','--to','acme','-j','1','--db',s+'/compile_commands.json','--owned',s,'--readonly',s+'/dep','--store',d+'/store','--summary',d+'/summary.json','--relative-to',s,'--patch',d+'/final.patch','--vfs',d+'/vfs.json','--declared',d+'/d.decl']+(['--site-ladders'] if lad else [])
    r=subprocess.run(a,capture_output=True,text=True,env=env)
    open(d+'/console','w').write(r.stdout+'\n---\n'+r.stderr)
    if r.returncode: return 'RC%d %s'%(r.returncode,(r.stdout+r.stderr)[-200:])
    j=json.load(open(d+'/summary.json')); p=open(d+'/final.patch').read()
    subprocess.run(['cp','-r',s,d+'/post'],check=True)
    if p: subprocess.run(['patch','-s','-p'+('1' if '+++ b/' in p else '0'),'-d',d+'/post'],input=p,text=True,check=True)
    chg=0
    for u in units:
        x,y=lits(s,u,std),lits(d+'/post',u,std)
        chg+= sum(1 for q,w in zip(x,y) if q!=w)+abs(len(x)-len(y))
    vals=[]
    for c in ('clang++-19','g++'):
        for t in ('src','post'):
            x=subprocess.run([c,'-std='+std,'-w',*units,'-o',d+f'/{t}.exe'],cwd=d+'/'+t,capture_output=True,text=True)
            vals.append('X' if x.returncode else str(subprocess.run([d+f'/{t}.exe']).returncode))
    st=j.get('strings',{}); notes=[l for l in r.stdout.splitlines() if l.startswith('note: stringised')]
    end=[l for l in r.stdout.splitlines() if l.startswith('migrate run:')][-1]
    m=re.search(r'strings changed (\S+)',end)
    pub=(j['rounds'][-1].get('publication') or {})
    try: rec=json.load(open(d+'/store/strings.json'))['strings']==st
    except Exception: rec=None
    named=bool(notes) and st.get('changed',0)>0 and m is not None
    flag='SILENT' if chg and not named else 'PARTLY' if chg>len(units)*(st.get('markers') or 0) else ('SPURIOUS' if named and not chg else 'ok')
    return f"{flag} literals={chg} console={len(notes)} summary={st.get('changed')}/{st.get('markers')} end={m and m.group(1)} rec={rec} {j['stop_reason']} {'patch' if p else 'empty'} unver={pub.get('unverified')} run={'/'.join(vals)}"
if __name__=='__main__':
    only=sys.argv[4:] or list(C)
    T=[(n,s,l) for n in only for s in os.environ.get('STDS','c++17,c++20,c++23').split(',') for l in (False,True)]
    def w(t):
        try: r=go(*t)
        except Exception as e: r='ERR '+repr(e)[:300]
        return f"{t[0]:14} {t[1]} {'lad' if t[2] else 'ord'} {r}"
    with ThreadPoolExecutor(N) as e:
        for l in e.map(w,T): print(l,flush=True)
