# usage: f1.py <slip> <out> <n> [cases] ; adds cases with indeterminate rows, traces per case
import sys,os,json
sys.path.insert(0,'$NOTES/628-files')
import probe as P
from concurrent.futures import ThreadPoolExecutor
old=set(P.C); one=P.one; X=P.X; E=f'EX({X})'
one('vla',f'int main() {{ int n = 1; int a[n]; a[0] = 0; return {E} - 1 + a[0]; }}')
one('vlaptr',f'int main() {{ int n = 1; int b[1] = {{0}}; int (*p)[n] = (int (*)[n])&b; return {E} - 1 + (p == nullptr); }}')
one('vlasize',f'int main() {{ int a[{E}]; a[0] = 0; return int(sizeof a / sizeof a[0]) - 1 + a[0]; }}')
one('vlacast',f'int main() {{ int n = 1; int b[1] = {{0}}; return {E} - 1 + ((int (*)[n])&b == nullptr); }}')
one('vlasizeof',f'int main() {{ int n = 4; return int(sizeof(int[n])) - 16 + {E} - 1; }}')
one('vis',f'namespace o __attribute__((visibility("hidden"))) {{ int h(int); }}\nnamespace o {{ int h(int t) {{ return {E} - 1 + t; }} }}\nint main() {{ return o::h(0); }}')
one('vistmpl',f'namespace o __attribute__((visibility("hidden"))) {{ template <class T> int h(T); }}\nnamespace o {{ template <class T> int h(T t) {{ return {E} - 1 + t; }} }}\nint main() {{ return o::h(0); }}')
one('asmgoto',f'int main() {{ asm goto("" :::: l); l: return {E} - 1; }}')
one('asminout',f'int main() {{ int v = 0; asm("" : "+r"(v)); return {E} - 1 + v; }}')
one('indlambda',f'int main() {{ struct Q *p = nullptr; return [&] {{ return {E} + (p != nullptr); }}() - 1; }}')
one('lamindet',f'int main() {{ return [] {{ struct Q *p = nullptr; return {E} + (p != nullptr); }}() - 1; }}')
one('localclsindet',f'int main() {{ struct M {{ int g() {{ struct Q *p = nullptr; return {E} + (p != nullptr); }} }}; return M{{}}.g() - 1; }}')
one('tmplindet',f'template <class T> int g(T) {{ struct Q *p = nullptr; return {E} + (p != nullptr); }}\nint main() {{ return g(0) - 1; }}')
one('defargindet',f'int g(int v = {E}, struct Q *p = nullptr) {{ return v + (p != nullptr); }}\nint main() {{ return g() - 1; }}')
one('nsdmiindet',f'struct M {{ int x = {E}; struct Q *q = nullptr; }};\nint main() {{ return M{{}}.x - 1; }}')
one('varindet',f'int n = {E};\nint main() {{ struct Q *p = (struct Q *)0; return n - 1 + (p != nullptr); }}')
one('stmtexpr2',f'int main() {{ int n = 1; return ({{ int a[n]; a[0] = {E}; a[0]; }}) - 1; }}')
one('noex2',f'void nn() noexcept(noexcept({E})) {{}}\nint main() {{ return noexcept(nn()) ? 5 : 0; }}')
one('szta',f'template <unsigned long N> struct A {{ static constexpr int v = N; }};\nint main() {{ return A<sizeof({E})>::v - 4; }}')
one('szbound',f'int a[sizeof({E})];\nint main() {{ return int(sizeof a) - 16; }}')
one('szboundloc',f'int main() {{ int a[sizeof({E})]; return int(sizeof a) - 16; }}')
one('vaindet',f'#define V(...) check((__VA_ARGS__), #__VA_ARGS__)\nint main() {{ struct Q *p = nullptr; return V({X}) - 1 + (p != nullptr); }}')
one('multiindet',f'#define TW(a, b) check((a) + (b), #a #b)\nint main() {{ struct Q *p = nullptr; return TW({X}, {X}) - 2 + (p != nullptr); }}')
one('arrindet',f'int main() {{ struct Q *p = nullptr; const char q[] = STR({X}); return (q[0] == \'d\' ? 0 : 5) + (p != nullptr); }}')
one('refindet',f'int main() {{ struct Q *p = nullptr; const auto &s = STR({X}); return (s[0] == \'d\' ? 0 : 5) + (p != nullptr); }}')
one('u8indet',f'#define U8(e) L###e\nint main() {{ struct Q *p = nullptr; const wchar_t *w = U8({X}); return (w[0] == L\'d\' ? 0 : 5) + (p != nullptr); }}')
one('idxindet',f'int main() {{ struct Q *p = nullptr; return (STR({X})[0] == \'d\' ? 0 : 5) + (p != nullptr); }}')
one('usingindet',f'struct Bz {{ int v = 1; }};\nint main() {{ struct Q *p = nullptr; for (int i = {E}; i == 6; ++i) return 5; return p != nullptr; }}')
one('cindet',P.CE+f'int main() {{ struct Q *p = nullptr; constexpr int z = {P.K}; return z - 1 + (p != nullptr); }}')
one('cboundindet',P.CE+f'int main() {{ struct Q *p = nullptr; int z[{P.K}]; return int(sizeof z / sizeof z[0]) - 1 + (p != nullptr); }}')
one('ctargindet',P.CE+f'template <int N> struct N1 {{ static constexpr int v = N; }};\nint main() {{ struct Q *p = nullptr; return N1<{P.K}>::v - 1 + (p != nullptr); }}')

F='legacy::detail::f(legacy::detail::S{})'; Q='struct Q *p = nullptr; '; Z=' + (p != nullptr)'
D="'l'"
one('F_wide',f'#define W(e) L###e\nint main() {{ {Q}const wchar_t *w = W({F}); return (w[0] == L{D} ? 0 : 5){Z}; }}')
one('F_u8',f'#define W(e) u8###e\nint main() {{ {Q}auto *w = W({F}); return (w[0] == {D} ? 0 : 5){Z}; }}')
one('F_udl',f'constexpr int operator""_h(const char *s, unsigned long) {{ return s[0] == {D} ? 0 : 5; }}\n#define H(e) #e##_h\nint main() {{ {Q}return H({F}){Z}; }}')
one('F_arr',f'int main() {{ {Q}const char q[] = STR({F}); return (q[0] == {D} ? 0 : 5){Z}; }}')
one('F_ref',f'int main() {{ {Q}const auto &q = STR({F}); return (q[0] == {D} ? 0 : 5){Z}; }}')
one('F_size',f'int main() {{ {Q}return int(sizeof(STR({F}))) - 39{Z}; }}')
one('F_idx',f'int main() {{ {Q}return (STR({F})[0] == {D} ? 0 : 5){Z}; }}')
one('F_vaopt',f'#define VO(...) __VA_OPT__(#__VA_ARGS__)\nint main() {{ {Q}const char *q = VO({F}); return (q[0] == {D} ? 0 : 5){Z}; }}')
one('F_strvaopt',f'#define VO(...) #__VA_OPT__(__VA_ARGS__)\nint main() {{ {Q}const char *q = VO({F}); return (q[0] == {D} ? 0 : 5){Z}; }}')
one('F_pastearg',f'#define G2(a, e) #e\n#define G1(a, e) G2(a, a##e)\nint main() {{ {Q}const char *q = G1(, {F}); return (q[0] == {D} ? 0 : 5){Z}; }}')
one('F_xstr',f'#define XS(e) STR(e)\n#define NM legacy::detail::f\nint main() {{ {Q}const char *q = XS(NM); return (q[0] == {D} ? 0 : 5){Z}; }}')
one('F_func',f'int main() {{ {Q}const char *q = __PRETTY_FUNCTION__; return (q[0] == \'i\' ? 0 : 5){Z}; }}')
one('F_pretty',f'namespace legacy {{ inline int pf() {{ {Q}const char *q = __PRETTY_FUNCTION__; return (q[4] == {D} ? 0 : 5){Z}; }} }}\nint main() {{ return legacy::pf(); }}')
one('F_vlasize',f'#define VB(e) check((e), #e) \nint main() {{ int a[VB({X})]; a[0] = 0; const char *q = STR({F}); return (q[0] == {D} ? 0 : 5) + a[0]; }}')
one('F_asm',f'int main() {{ {Q}asm("# " STR({F})); return p != nullptr; }}')
one('F_dep',f'template <class T> int g(T) {{ {Q}const char q[] = STR({F}); return (q[0] == {D} ? 0 : 5){Z}; }}\nint main() {{ return g(0); }}')
one('F_decl',f'int main() {{ {Q}decltype({E}) z = 0; return z{Z}; }}')
one('F_other',f'int g() {{ {Q}return p != nullptr; }}\nint main() {{ decltype({E}) z = 0; return z + g(); }}')
new=[c for c in P.C if c not in old]
names=sys.argv[4:] or ['plain','indet_elab','indet_other','indet_hdr','n_cast','n_if','n_function','decltype','u_nsdecltype','u_alias','u_trail','u_noexcept','u_sizeof']+new
def go(t):
    n,s,l=t
    f=f"{sys.argv[2]}/{n}-{s}-{'l' if l else 'o'}.trace"
    if os.path.exists(f): os.remove(f)
    import subprocess
    env=dict(P.env,SLIP_TRACE=f)
    class SP: pass
    try: r=P.go(n,s,l,) if False else run(n,s,l,env)
    except Exception as e: r='ERR '+repr(e)[:300]
    return f"{n:14} {s} {'lad' if l else 'ord'} {r}"
import threading,subprocess
real=subprocess.run
def run(n,s,l,env):
    # P.env is shared: give each case its own by wrapping
    loc.env=env
    return P.go(n,s,l)
loc=threading.local()
class S:
    def __getattr__(self,k): return getattr(subprocess,k)
    def run(self,a,**k):
        if a[0]==P.SLIP: k['env']=loc.env
        return real(a,**k)
P.subprocess=S()
if __name__=='__main__':
    os.makedirs(sys.argv[2],exist_ok=True)
    T=[(n,s,l) for n in names for s in os.environ.get('STDS','c++20').split(',') for l in (False,True)]
    with ThreadPoolExecutor(int(sys.argv[3])) as e:
        for l in e.map(go,T): print(l,flush=True)
