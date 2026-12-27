import shutil,os
X='$BUILD/777-scratch/x/'; S='$BUILD/785-scratch/vla'; os.makedirs(S,exist_ok=True)
T='template<class T> inline int operator+(T, long) { return 50; }'
def mk(n,dep=None,own=None,r=None):
    d=f'{S}/fz-{n}/src'; shutil.rmtree(f'{S}/fz-{n}',ignore_errors=True); shutil.copytree(X+'fz-bound/src',d)
    if os.path.exists(d+'/compile_commands.json'): os.remove(d+'/compile_commands.json')
    for f,e in(('dep/d.h',dep),('own.h',own),('r.cpp',r)):
        if e: s=open(d+'/'+f).read(); assert e[0] in s,(n,f); open(d+'/'+f,'w').write(s.replace(*e))
O=('struct L { L(E) {} };','struct L { L(Unit) {} };'); U=('E{} + 1L','Unit{} + 1L')
mk('b'); mk('b-right',(' '+T,''))
mk('b-outside',None,None,('int a[E{} + 1L]; a[0] = 0;','int k = E{} + 1L; int a[k]; a[0] = 0;'))
mk('b-novla',None,None,('int a[E{} + 1L]; a[0] = 0;','int a[7]; a[0] = 0;'))
mk('b-exact',(T,'struct Q { template<class T> Q(T) {} }; inline int operator+(Q, long) { return 50; }'))
mk('b-plain',(T,'inline int operator+(Unit, long) { return 50; }'),O,U)
mk('b-plain-right',(T,'inline int operator+(Unit, char*) { return 50; }'),O,U)
C=('struct L { L(E) {} }; inline int operator+(L, long)','struct L { L(Unit) {} }; inline int len(L, long)'); V=('E{} + 1L','len(Unit{}, 1L)')
mk('b-call',(T,'inline int len(Unit, long) { return 50; }'),C,V)
mk('b-call-right',(T,'inline int len(Unit, char*) { return 50; }'),C,V)
B='''    using namespace util;
    int a[E{} + 1L]; a[0] = 0;
    return weigh(Tag<Unit>{}) + (int)(sizeof(a) / sizeof(int)) + pick(lib::Arg{}, 1);
}'''
def body(n,new,right=False):
    mk(n,(' '+T,'') if right else None,None,('int footprint() {\n'+B,new))
for r in(False,True):
    s='-right' if r else ''
    body('b-lambda'+s,'int footprint() { return [] {\n'+B+'(); }',r)
    body('b-tmpl'+s,'template<class X> int of(X) {\n'+B+'\nint footprint() { return of(1) + of(\'a\') - 16; }',r)
    body('b-local'+s,'int footprint() { struct Q { int m() {\n'+B+' }; return Q{}.m(); }',r)
    body('b-generic'+s,'int footprint() { return [](auto) {\n'+B+'(1); }',r)
    body('b-sizeof'+s,'int footprint() {\n    using namespace util;\n    return weigh(Tag<Unit>{}) + (int)(sizeof(int[E{} + 1L]) / sizeof(int)) + pick(lib::Arg{}, 1);\n}',r)
    body('b-ptr'+s,'int footprint() {\n    using namespace util;\n    int n = 1; int (*p)[E{} + 1L] = nullptr; (void)n;\n    return weigh(Tag<Unit>{}) + (int)(sizeof(*p) / sizeof(int)) + pick(lib::Arg{}, 1);\n}',r)
    body('b-decl'+s,'int footprint() {\n    using namespace util;\n    int n = 1; int b[n]; b[0] = 0; using R = decltype(E{} + 1L); (void)R{};\n    return weigh(Tag<Unit>{}) + [&](int x = E{} + 1L) { return x; }() + pick(lib::Arg{}, 1);\n}',r)
