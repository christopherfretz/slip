"""WP-641: every holder kind, right (fail_) and wrong (sel_) twin; runs q5's one() with own binaries"""
import sys,os,pathlib
sys.argv,argv=[sys.argv[0]],sys.argv[1:]
sys.path.insert(0,'$BUILD/609-scratch/q1')
import q5
q5.B={'main':'$BUILD/609-scratch/slip-m3d','head':os.environ.get('HEAD_BIN','$BUILD/target/641/debug/slip')}
q5.H=pathlib.Path('$BUILD/641-scratch/q'); q5.P.clear()
K={ # name: (pre, body, standards)
'plain':('','return RO | WO;'),
'var':('','unsigned B = RO | WO; return B;'),
'static_var':('','static unsigned B = RO | WO; return B;'),
'constexpr_var':('','constexpr unsigned B = RO | WO; return B;'),
'if_var':('','if (unsigned B = RO | WO) return B; return 0;'),
'lambda':('','auto l = [] { return RO | WO; }; return l();'),
'lambda_var':('','return [] { unsigned B = RO | WO; return B; }();'),
'generic':('','return [](auto) { return RO | WO; }(0);'),
'generic_dep':('','return [](auto a) { return a | WO; }(RO);'),
'generic_var':('','return [](auto a) { unsigned B = a | WO; return B; }(RO);'),
'generic_ndvar':('','return [](auto) { unsigned B = RO | WO; return B; }(0);'),
'nested':('','return [] { return [] { return RO | WO; }(); }();'),
'nested_generic':('','return [](auto) { return [] { return RO | WO; }(); }(0);'),
'nested_generic_dep':('','return [](auto a) { return [=] { return a | WO; }(); }(RO);'),
'capture':('','return [x = RO | WO] { return x; }();'),
'local_enum':('','enum { Z = RO | WO }; return Z;'),
'local_alias':('','using X = char[RO | WO]; return sizeof(X);'),
'nsdmi_lambda':('struct G { unsigned b = [] { return RO | WO; }(); };','return G().b;'),
'nsdmi_lambda_var':('struct G { unsigned b = [] { unsigned B = RO | WO; return B; }(); };','return G().b;'),
'default_arg':('inline unsigned g(unsigned b = RO | WO) { return b; }','return g();'),
'default_arg_lambda':('inline unsigned g(unsigned b = [] { return RO | WO; }()) { return b; }','return g();'),
'lambda_default_arg':('','return [](unsigned b = RO | WO) { return b; }();'),
'ctor_lambda':('struct G { unsigned b; G() { auto l = [] { return RO | WO; }; b = l(); } };','return G().b;'),
'ctor_init_lambda':('struct G { unsigned b; G() : b([] { return RO | WO; }()) {} };','return G().b;'),
'ctor_var':('struct G { unsigned b; G() { unsigned B = RO | WO; b = B; } };','return G().b;'),
'twice_lambda':('template <class T> unsigned g() { auto l = [] { return RO | WO; }; return l(); }','return g<int>() + g<char>() - g<int>();'),
'twice_var':('template <class T> unsigned g() { unsigned B = RO | WO; return B; }','return g<int>() + g<char>() - g<int>();'),
'twice_dep':('template <class T> unsigned g(T a) { auto l = [=] { return a | T(5); }; return l(); } enum Other { OT = 2 };','return g(RO);'),
'twice_dep2':('template <class T, int N> unsigned g(T a) { auto l = [=] { unsigned B = a | T(5); return B; }; return l(); }','return g<Flags, 1>(RO) + g<Flags, 2>(RO) - g<Flags, 1>(RO);'),
'class_tmpl':('template <class T> struct G { unsigned g(T a) { return [=] { return a | T(5); }(); } };','return G<Flags>().g(RO);'),
'class_tmpl_nsdmi':('template <class T> struct G { unsigned b = [] { return T(2) | T(5); }(); };','return G<Flags>().b;'),
'class_tmpl_defarg':('template <class T> struct G { unsigned g(unsigned b = [] { return T(2) | T(5); }()) { return b; } };','return G<Flags>().g();'),
'ntt_default':('template <int N = (RO | WO)> unsigned g() { return N; }','return g<>();'),
'global_lambda':('inline unsigned v = [] { return RO | WO; }();','return v;'),
'member_lambda':('struct G { static inline unsigned v = [] { return RO | WO; }(); };','return G::v;'),
'var_tmpl_lambda':('template <class T> inline unsigned v = [] { return T(2) | T(5); }();','return v<Flags>;'),
'requires':('','if (requires { RO | WO; }) return RO | WO; return 1;',20),
'type_lambda':('','using X = decltype([] { return RO | WO; }); return X{}();',20),
'type_lambda_var':('','decltype([] { return RO | WO; }) x; return x();',20),
'bound_lambda':('','char a[[] { return RO | WO; }()]; return sizeof a;',20),
'sizeof_lambda':('','return sizeof(char[[] { return RO | WO; }()]);',20),
'alias_lambda':('using X = decltype([] { return RO | WO; });','return X{}();',20),
'field_lambda_type':('struct G { decltype([] { return RO | WO; }) x; };','return G().x();',20),
'concept_lambda':('template <class T> concept C = [] { return (RO | WO) == 7; }();','return C<int> ? 7 : 50;',20),
'constraint_lambda':('template <class T> requires ([] { return (RO | WO) == 7; }()) unsigned g(T) { return 7; } inline unsigned g(...) { return 50; }','return g(0);',20),
'tparam_lambda':('template <class T, auto V = [] { return RO | WO; }> unsigned g() { return V(); }','return g<int>();',20),
'nttp_lambda':('template <class T, int N = [] { return RO | WO; }()> unsigned g() { return N; }','return g<int>();',20),
'noexcept_lambda':('inline unsigned g() noexcept([] { return (RO | WO) == 7; }()) { return 0; }','return noexcept(g()) ? 7 : 50;',20),
'return_lambda':('inline auto g() -> char (*)[[] { return RO | WO; }()] { return nullptr; }','return sizeof(*g());',20),
# out of the package: members of a local class
'out_member':('','struct G { unsigned g() { return RO | WO; } }; return G().g();'),
'out_nsdmi':('','struct G { unsigned b = RO | WO; }; return G().b;'),
'out_ctorinit':('','struct G { unsigned b; G() : b(RO | WO) {} }; return G().b;'),
'out_mvar':('','struct G { unsigned g() { unsigned B = RO | WO; return B; } }; return G().g();'),
'out_mlambda':('','struct G { unsigned g() { return [] { return RO | WO; }(); } }; return G().g();'),
'out_nested':('','struct G { struct K { unsigned g() { return RO | WO; } }; }; return G::K().g();'),
'out_static':('','struct G { static unsigned g() { return RO | WO; } }; return G::g();'),
'out_in_lambda':('','return [] { struct G { unsigned g() { return RO | WO; } }; return G().g(); }();'),
}
for tag,mask in(('fail','false'),('sel','true')):
    for n,x in K.items(): q5.P[tag+'_'+n]=q5.v(x[1],pre=x[0]+' ',mask=mask)
_sh=q5.sh
def sh(x,**k):
    x=[str(i) for i in x]
    if x[1:3]==['migrate','run']: x+=['--readonly',str(pathlib.Path(x[x.index('--db')+1]).parent/'bm.h')]
    return _sh(x,**k)
q5.sh=sh
if os.environ.get('HAND'):
    class Q: returncode=0; stdout=stderr=''
    def run(slip,r,src,std,b): (r/b).mkdir(); return r/b,{},Q
    q5.run=run; q5.H=q5.H/'hand'
    if os.environ['HAND']=='head': q5.B.pop('main')
D=q5.BM.replace('namespace llvm::sys','namespace llvm::msys { template <class E> constexpr int operator|(E, E) { return 50; } }\nnamespace llvm::sys')
K.update({
'ret_type_lambda':('inline decltype([] { return RO | WO; }) g() { return {}; }','return g()();',20),
'param_type_lambda':('inline unsigned g(decltype([] { return RO | WO; }) x) { return x(); }','return g({});',20),
'typedef_lambda':('typedef decltype([] { return RO | WO; }) X;','return X{}();',20),
'local_alias_lambda':('','typedef decltype([] { return RO | WO; }) X; X x; return x();',20),
'static_type_lambda':('struct G { static inline decltype([] { return RO | WO; }) x; };','return G::x();',20),
'class_tmpl_type':('template <class T> struct G { decltype([] { return T(2) | T(5); }) x; };','return G<Flags>().x();',20),
'targ_lambda':('template <class T> struct G { T x; };','return G<decltype([] { return RO | WO; })>().x();',20),
'base_lambda':('struct G : decltype([] { return RO | WO; }) {};','return G()();',20),
'for_init':('','for (unsigned B = RO | WO;;) return B;'),
'range_for':('','int a[] = {RO | WO}; for (int x : a) return x; return 0;'),
'cond_var':('','switch (int B = RO | WO) { default: return B; }'),
'this_capture':('struct G { unsigned g() { return [this] { return RO | WO; }(); } };','return G().g();'),
'conv_lambda':('','unsigned (*p)() = [] { return unsigned(RO | WO); }; return p();'),
})
if os.environ.get('CAST'):
    q5.P.clear()
    import re as _r
    for n,x in K.items():
        f=lambda t:t.replace('RO | WO','int(RO | WO)').replace('T(2) | T(5)','int(T(2) | T(5))').replace('a | WO','int(a | WO)')
        q5.P['fail_'+n]=q5.v(f(x[1]),pre=f(x[0])+' ',mask='false'); q5.P['sel_'+n]=q5.v(f(x[1]),pre=f(x[0])+' ',mask='true')
        a=q5.v(f(x[1]),pre=f(x[0])+' ',mask='false'); q5.P['dest_'+n]=(a[0],a[1],D%'false')
    q5.H=q5.H/'cast'; q5.H.mkdir(exist_ok=True)
S={n:(x[2] if len(x)>2 else 17) for n,x in K.items()}
if __name__=='__main__':
    T=[(n,s) for n in q5.P if not argv or any(n==a or n.split('_',1)[1]==a for a in argv) for s in('c++17','c++20','c++23') if int(s[3:])>=S[n.split('_',1)[1]]]
    if os.environ.get('STD'): T=[t for t in T if t[1]==os.environ['STD']]
    from concurrent.futures import ThreadPoolExecutor
    with ThreadPoolExecutor(5) as ex:
        for x in ex.map(q5.one,T): print(x,end='',flush=True)
