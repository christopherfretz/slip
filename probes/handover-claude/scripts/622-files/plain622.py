#!/usr/bin/env python3
# plain622.py [glob] : plain C-linkage entities declared in two namespaces, by hand images (no slip).
# Each program is written with OWN for the owned namespace: before = legacy, after = acme. `R` is the read-only
# half (always legacy). Every cell: before/after x standard x compiler x -O0/-O2 -> value, or NOBUILD / NOLINK.
import sys,os,subprocess,fnmatch,json,itertools
from concurrent.futures import ThreadPoolExecutor
CC={'clang19':'clang++-19','gcc14':'g++-14','gcc16':'$BUILD/gcc16/g++-16'}
S='$BUILD/622-scratch/plain'
P={}
def add(name,**f): P[name]={k.replace('__','.').replace('_cpp','.cpp').replace('_h','.h'):v for k,v in f.items()}
R=lambda s:'namespace legacy { '+s+' }\n'
O=lambda s:'namespace OWN { '+s+' }\n'
# ---------- 1. functions
fdecl='extern "C" int h(int);'; fdef='extern "C" int h(int a) { return a + 40; }'
def orders(name,ro,own,main,ropos=('ro1','own1')):
    for o in ropos:
        inc=[ro,own] if o=='ro1' else [own,ro]
        add(f'{name}-{o}',main_cpp=''.join(inc)+main)
use='int main() { return OWN::h(1) + legacy::h(2) - 42; }\n'          # 41+42-42 = 41
# one file; definition owned / read-only
orders('1-def-own',R(fdecl),O(fdef),use)
orders('1-def-ro',R(fdef),O(fdecl),use)
orders('1-both-decl',R(fdecl),O(fdecl),use+'\nextern "C" int h(int a) { return a + 40; }\n')
# two files: the definition's file sees both, or only its own half
for d,(ro,own) in {'own':(fdecl,fdef),'ro':(fdef,fdecl)}.items():
    decls=R(fdecl)+O(fdecl)
    add(f'1-def-{d}-two-files-both',main_cpp=decls+use,b_cpp=decls+(O if d=='own' else R)(fdef))
    add(f'1-def-{d}-two-files-half',main_cpp=decls+use,b_cpp=(O if d=='own' else R)(fdef))
for side,(ro,own) in {'ro':('extern "C" int h(int) noexcept;',fdef),'own':(fdecl,'extern "C" int h(int a) noexcept { return a + 40; }'),
                      'both':('extern "C" int h(int) noexcept;','extern "C" int h(int a) noexcept { return a + 40; }')}.items():
    orders(f'1-noexcept-{side}',R(ro),O(own),'int main() { return OWN::h(1) + legacy::h(2) - 42 + 100 * noexcept(OWN::h(1)) + 10 * noexcept(legacy::h(1)); }\n')
# block-scope redeclarations, in a caller of either namespace
for w,ns in (('ro','legacy'),('own','OWN')):
    blk='namespace %s { extern "C" int cal() { int h(int); return h(1); } }\n'%ns
    orders(f'1-block-in-{w}',R(fdecl),O(fdef),blk+'int main() { return %s::cal(); }\n'%ns)
    orders(f'1-block-in-{w}-def-ro',R(fdef),O(fdecl),blk+'int main() { return %s::cal(); }\n'%ns)
orders('1-block-global',R(fdecl),O(fdef),'extern "C" int cal() { int h(int); return h(1) + legacy::h(1) + OWN::h(1) - 82; }\nint main() { return cal(); }\n')
# recursion, inlining and purity
orders('1-recursive',R('extern "C" int h(int);'),O('extern "C" int h(int a) { return a ? legacy::h(a - 1) + 1 : 40; }'),use)
orders('1-state',R('extern "C" int h(int);'),O('int n = 40; extern "C" int h(int a) { n += a; return n; }'),
  'int main() { int x = OWN::h(1); int y = legacy::h(1); return x + y - 42; }\n')
orders('1-pure',R('extern "C" int h(const int*) __attribute__((pure));'),O('extern "C" int h(const int* p) { return *p; }'),
  'int main() { int v = 1; int a = OWN::h(&v); v = 2; int b = legacy::h(&v); return a * 10 + b; }\n')
orders('1-ref-arg',R('extern "C" void h(int*);'),O('extern "C" void h(int* p) { *p += 1; }'),
  'int main() { int v = 40; OWN::h(&v); legacy::h(&v); return v; }\n')
orders('1-static-init',R(fdecl),O(fdef),'int g1 = OWN::h(1); int g2 = legacy::h(2);\nint main() { return g1 + g2 - 42; }\n')
orders('1-tmpl-arg',R(fdecl),O(fdef),'template <int (*F)(int)> int run() { return F(1); }\nint main() { return run<&OWN::h>() + run<&legacy::h>() - 41; }\n')
orders('1-static-local',R('extern "C" int h();'),O('extern "C" int h() { static int n = 40; return ++n; }'),'int main() { int a = OWN::h(); int b = legacy::h(); return a + b - 42; }\n')
# attributes that one declaration only holds
A='int main() { return OWN::h(1) + legacy::h(2) - 42; }\n'
for n,at in {'asm':'__asm__("other_h")','weak':'__attribute__((weak))','hidden':'__attribute__((visibility("hidden")))','const':'__attribute__((const))',
             'noinline':'__attribute__((noinline))','used':'__attribute__((used))','section':'__attribute__((section(".text.h")))'}.items():
    orders(f'1-attr-{n}-on-ro',R(f'extern "C" int h(int) {at};'),O(fdef),A,('ro1',))
    add(f'1-attr-{n}-on-ro-two-files',main_cpp=R(f'extern "C" int h(int) {at};')+O(fdecl)+A,b_cpp=R(f'extern "C" int h(int) {at};')+O(fdef))
orders('1-attr-ctor-on-ro',R('extern int st; extern "C" void h() __attribute__((constructor));'),O('extern "C" void h() { legacy::st = 41; }'),
  'namespace legacy { int st = 1; }\nint main() { return legacy::st; }\n',('ro1',))
orders('1-attr-weak-other-def',R('extern "C" int h(int) __attribute__((weak));'),O(fdecl),'int main() { return legacy::h ? OWN::h(1) : 7; }\n',('ro1',))
orders('1-attr-noreturn-on-ro',R('extern "C" [[noreturn]] void h(int);'),O('extern "C" void h(int a) { __builtin_exit(a); }'),
  'int f(int a) { if (a) OWN::h(41); return 3; }\nint main() { return f(1); }\n',('ro1',))
orders('1-attr-nonnull-on-ro',R('extern "C" int h(const int*) __attribute__((nonnull));'),O('extern "C" int h(const int* p) { return p ? *p : 41; }'),
  'int main(int c, char**) { const int* p = c > 5 ? &c : nullptr; return OWN::h(p); }\n',('ro1',))
orders('1-nodiscard-on-ro',R('extern "C" [[nodiscard]] int h(int);'),O(fdef),A,('ro1',))
orders('1-alias',R(fdecl),O(fdef+' extern "C" int h2(int) __attribute__((alias("h")));'),'int main() { return OWN::h2(1); }\n',('ro1',))
orders('1-builtin-name',R('extern "C" int abs(int);'),O('extern "C" int abs(int);'),'int main() { int v = -20; return OWN::abs(v) + legacy::abs(v - 1); }\n')
# overriding deduced properties
orders('1-decltype',R(fdecl),O(fdef),'template <class T> auto k(T t) -> decltype(legacy::h(t)) { return OWN::h(t); }\nint main() { return k(1); }\n')
orders('1-constant-p',R(fdecl),O(fdef),'int main() { return __builtin_constant_p(OWN::h(1)) ? OWN::h(1) : legacy::h(1); }\n')
orders('1-friend-ro',R('struct N { friend int fr(N); int n = 40; }; extern "C" int h(N);'),O('extern "C" int h(legacy::N n) { return 41; }'),'int main() { return h(legacy::N()) ; }\n')
orders('1-friend-class',R('extern "C" int h(int);\n class K { int n = 40; friend int h(int); };'),O('extern "C" int h(int a) { legacy::K k; return k.n + a; }'),'int main() { return OWN::h(1); }\n',('ro1',))
orders('1-friend-class-ro-def',R('class K; extern "C" int h(K&, int); class K { int n = 40; friend int h(K&, int); }; extern "C" int h(K& k, int a) { return k.n + a; }'),O('extern "C" int h(legacy::K&, int);'),'int main() { legacy::K k; return OWN::h(k, 1); }\n',('ro1',))
# ---------- 2. default arguments
orders('2-default-on-ro',R('extern "C" int h(int a = 1);'),O(fdef),'int main() { return legacy::h(); }\n',('ro1',))
orders('2-default-on-ro-own-call',R('extern "C" int h(int a = 1);'),O(fdef),'int main() { return OWN::h(); }\n',('ro1',))
orders('2-default-on-own',R(fdecl),O('extern "C" int h(int a = 1) { return a + 40; }'),'int main() { return OWN::h(); }\n',('ro1',))
orders('2-default-on-own-ro-call',R(fdecl),O('extern "C" int h(int a = 1) { return a + 40; }'),'int main() { return legacy::h(); }\n',('ro1',))
orders('2-default-each-param',R('extern "C" int h(int a, int b = 1);'),O('extern "C" int h(int a = 2, int b) { return a + b + 38; }'),'int main() { return OWN::h(); }\n',('ro1',))
orders('2-default-sfinae',R('extern "C" int h(int a = 1);'),O(fdef),
  'template <class T> auto k(T) -> decltype(OWN::h(), T()) { return 1; }\nint k(...) { return 2; }\nint main() { return k(0); }\n',('ro1',))
# ---------- 3. non-const variables
vd='extern "C" int v;'; vdef='extern "C" { int v = 40; }'
orders('3-read',R(vd),O(vdef),'int main() { return OWN::v + legacy::v - 39; }\n')
orders('3-write-own-read-ro',R(vd),O(vdef),'int main() { OWN::v = 1; legacy::v = 2; return OWN::v; }\n')
orders('3-write-ro-read-own-fn',R(vd),O(vdef),'__attribute__((noinline)) int f(int n) { int s = OWN::v; for (int i = 0; i < n; ++i) legacy::v += 1; return s * 0 + OWN::v; }\nint main(int c, char**) { return f(c); }\n')
orders('3-def-ro',R(vdef),O(vd),'int main() { OWN::v = 1; legacy::v = 2; return OWN::v; }\n')
add('3-two-files',main_cpp=R(vd)+O(vd)+'int main() { OWN::v = 1; legacy::v = 2; return OWN::v; }\n',b_cpp=O(vdef))
add('3-two-files-def-ro',main_cpp=R(vd)+O(vd)+'int main() { OWN::v = 1; legacy::v = 2; return OWN::v; }\n',b_cpp=R(vdef))
add('3-two-files-calls',main_cpp=R(vd+' inline int get() { return v; }')+O(vd+' inline void set(int x) { v = x; }')+'int main() { OWN::set(1); int a = legacy::get(); OWN::set(2); return a * 10 + legacy::get(); }\n',b_cpp=O(vdef))
orders('3-address',R(vd),O(vdef),'int main() { return &OWN::v == &legacy::v ? 1 : 2; }\n')
orders('3-pointer',R(vd),O(vdef),'int main() { int* p = &legacy::v; *p = 5; OWN::v = 6; return *p; }\n')
orders('3-array',R('extern "C" int v[];'),O('extern "C" { int v[3] = {1, 2, 3}; }'),'int main() { return sizeof(OWN::v) / sizeof(int) + legacy::v[2]; }\n')
orders('3-array-size-ro-name',R('extern "C" int v[];'),O('extern "C" { int v[3] = {1, 2, 3}; }'),'int main() { return sizeof(legacy::v) / sizeof(int); }\n')
orders('3-block',R(vd),O(vdef),'namespace legacy { extern "C" int f() { extern int v; return v; } }\nint main() { OWN::v = 7; return legacy::f(); }\n')
# ---------- 4. extern const without a visible initialiser
cd='extern "C" const int c;'; cdef='extern "C" { extern const int c = 41; }'
add('4-two-files',main_cpp=R(cd)+O(cd)+'int main() { return OWN::c + legacy::c - 41; }\n',b_cpp=R(cd)+O(cdef))
add('4-two-files-def-ro',main_cpp=R(cd)+O(cd)+'int main() { return OWN::c + legacy::c - 41; }\n',b_cpp=R(cdef))
orders('4-one-file',R(cd),O(cdef),'int main() { return OWN::c + legacy::c - 41; }\n')
orders('4-one-file-constant',R(cd),O(cdef),'template <class T, int V = legacy::c> int k(T) { return 1; }\ntemplate <class T> int k(...) { return 2; }\nint main() { return k<int>(0); }\n',('ro1',))
orders('4-one-file-bound',R(cd),O(cdef),'int a[legacy::c];\nint main() { return sizeof a / sizeof a[0]; }\n',('ro1',))
orders('4-address',R(cd),O(cdef),'int main() { return &OWN::c == &legacy::c ? 1 : 2; }\n')
add('4-dynamic',main_cpp=R(cd)+O(cd)+'int main() { const int* p = &OWN::c; return *p + legacy::c - 41; }\n',b_cpp='int seed() { return 41; }\n'+O('extern "C" { extern const int c = seed(); }'))
# ---------- 5. a using-directive that sees both
for q,body in {'both-directives':'using namespace legacy; using namespace OWN;','one-directive':'using namespace OWN;'}.items():
    orders(f'5-{q}-call',R(fdecl),O(fdef),body+'\nint main() { return h(1); }\n')
    orders(f'5-{q}-call-def-ro',R(fdef),O(fdecl),body+'\nint main() { return h(1); }\n')
    orders(f'5-{q}-var',R(vd),O(vdef),body+'\nint main() { return v; }\n')
    orders(f'5-{q}-addr',R(fdecl),O(fdef),body+'\nint main() { int (*p)(int) = h; return p(1); }\n')
orders('5-inside-legacy',R(fdecl),O(fdef),'namespace legacy { using namespace OWN; int f() { return h(1); } }\nint main() { return legacy::f(); }\n')
orders('5-using-decls',R(fdecl),O(fdef),'using legacy::h; using OWN::h;\nint main() { return h(1); }\n')
orders('5-using-decl-and-local',R(fdecl),O(fdef),'namespace OWN { using legacy::h; }\nint main() { return OWN::h(1); }\n')
orders('5-using-decls-var',R(vd),O(vdef),'using legacy::v; using OWN::v;\nint main() { return v; }\n')
orders('5-adl',R('struct N { int n; }; extern "C" int h(N);'),O('struct M { operator legacy::N() const { return {40}; } }; extern "C" int h(legacy::N n) { return n.n + 1; }\n'),
  'using namespace legacy; using namespace OWN;\nint main() { return h(legacy::N{40}); }\n',('ro1',))
orders('5-adl-two-classes',R('struct N { int n; }; extern "C" int h(N, ...);'),O('struct M { int m; }; extern "C" int h(legacy::N n, ...) { return n.n + 1; }'),
  'int main() { return h(legacy::N{40}, OWN::M{1}); }\n',('ro1',))
orders('5-default-both',R('extern "C" int h(int a = 1);'),O(fdef),'using namespace legacy; using namespace OWN;\nint main() { return h(); }\n',('ro1',))
orders('5-template-dep',R('struct N { int n; }; extern "C" int h(N);'),O('extern "C" int h(legacy::N n) { return n.n + 1; } template <class T> int k(T t) { return h(t); }'),
  'int main() { return OWN::k(legacy::N{40}); }\n',('ro1',))
# ---------- 6. addresses
orders('6-run',R(fdecl),O(fdef),'int main() { return &OWN::h == &legacy::h ? 1 : 2; }\n')
orders('6-run-def-ro',R(fdef),O(fdecl),'int main() { return &OWN::h == &legacy::h ? 1 : 2; }\n')
orders('6-run-variables',R(fdecl),O(fdef),'int (*volatile a)(int) = &OWN::h; int (*volatile b)(int) = &legacy::h;\nint main() { return a == b ? 1 : 2; }\n')
add('6-run-two-files',main_cpp=R(fdecl)+O(fdecl)+'int main() { return &OWN::h == &legacy::h ? 1 : 2; }\n',b_cpp=O(fdef))
orders('6-const',R(fdecl),O(fdef),'constexpr bool same = &OWN::h == &legacy::h;\nint main() { return same ? 1 : 2; }\n')
orders('6-const-def-ro',R(fdef),O(fdecl),'constexpr bool same = &OWN::h == &legacy::h;\nint main() { return same ? 1 : 2; }\n')
orders('6-const-if',R(fdecl),O(fdef),'int main() { if constexpr (&OWN::h == &legacy::h) return 1; else return 2; }\n')
orders('6-var-const',R(vd),O(vdef),'constexpr bool same = &OWN::v == &legacy::v;\nint main() { return same ? 1 : 2; }\n')
orders('6-tmpl-same',R(fdecl),O(fdef),'template <int (*F)(int)> struct A {};\ntemplate <class, class> struct S { static const int v = 2; };\ntemplate <class T> struct S<T, T> { static const int v = 1; };\nint main() { return S<A<&OWN::h>, A<&legacy::h>>::v; }\n')
orders('6-tmpl-spec',R(fdecl),O(fdef),'template <int (*F)(int)> struct A { static const int v = 2; };\ntemplate <> struct A<&legacy::h> { static const int v = 1; };\nint main() { return A<&OWN::h>::v; }\n')
orders('6-tmpl-static',R(fdecl),O(fdef),'template <int (*F)(int)> int cnt() { static int n; return ++n; }\nint main() { cnt<&OWN::h>(); return cnt<&legacy::h>(); }\n')
add('6-tmpl-two-files',main_cpp=R(fdecl)+O(fdecl)+'template <int (*F)(int)> int cnt() { static int n; return ++n; }\nint other();\nint main() { cnt<&OWN::h>(); return other(); }\n',
    b_cpp=R(fdecl)+O(fdef)+'template <int (*F)(int)> int cnt() { static int n; return ++n; }\nint other() { return cnt<&legacy::h>(); }\n')
# ---------- 7. overload sets with a C++-linkage overload
orders('7-cxx-in-ro',R(fdecl+' int h(long) { return 7; }'),O(fdef),'int main() { return OWN::h(1); }\n')
orders('7-cxx-in-ro-long',R(fdecl+' int h(long) { return 7; }'),O(fdef),'int main() { return legacy::h(1L); }\n')
orders('7-cxx-in-ro-named-ro',R(fdecl+' int h(long) { return 7; }'),O(fdef),'int main() { return legacy::h(1); }\n')
orders('7-cxx-in-own',R(fdecl),O(fdef+' int h(long) { return 7; }'),'int main() { return OWN::h(1) - OWN::h(1L); }\n')
orders('7-cxx-in-own-named-ro',R(fdecl),O(fdef+' int h(long) { return 7; }'),'int main() { return legacy::h(1); }\n')
orders('7-tmpl-in-ro',R(fdecl+' template <class T> int h(T) { return 7; }'),O(fdef),'int main() { return legacy::h(1) + legacy::h(1L); }\n')
orders('7-tmpl-in-own',R(fdecl),O(fdef+' template <class T> int h(T) { return 7; }'),'int main() { return OWN::h(1) + OWN::h(1L); }\n')
orders('7-directives',R(fdecl+' int h(long) { return 7; }'),O(fdef),'using namespace legacy; using namespace OWN;\nint main() { return h(1) - h(1L); }\n')
orders('7-using-merge',R(fdecl+' int h(long) { return 7; }'),O(fdef+' using legacy::h;'),'int main() { return OWN::h(1) - OWN::h(1L); }\n')
# ---------- 8. the two halves in two files, no file sees both
add('8-apart-fn',main_cpp=R(fdecl)+'int o();\nint main() { return legacy::h(1) * (legacy::h == (int (*)(int))nullptr ? 0 : 1) + o() - 41; }\n',b_cpp=O(fdef)+'int o() { return OWN::h(1); }\n')
add('8-apart-fn-address',main_cpp=R(fdecl)+'typedef int (*F)(int); F o();\nint main() { return o() == &legacy::h ? 1 : 2; }\n',b_cpp=O(fdef)+'typedef int (*F)(int); F o() { return &OWN::h; }\n')
add('8-apart-var',main_cpp=R(vd)+'void set(int);\nint main() { set(1); int a = legacy::v; set(2); legacy::v += 1; int get(); return a * 10 + get(); }\n',b_cpp=O(vdef)+'void set(int x) { OWN::v = x; }\nint get() { return OWN::v; }\n')
add('8-apart-var-address',main_cpp=R(vd)+'int* o();\nint main() { return o() == &legacy::v ? 1 : 2; }\n',b_cpp=O(vdef)+'int* o() { return &OWN::v; }\n')
add('8-apart-const',main_cpp=R(cd)+'int o();\nint main() { return legacy::c + o() - 41; }\n',b_cpp=O(cdef)+'int o() { return OWN::c; }\n')
add('8-apart-inline',main_cpp=R('extern "C" inline int h(int a) { return a + 40; }')+'int o();\nint main() { return legacy::h(1) + o() - 41; }\n',b_cpp=O('extern "C" inline int h(int a) { return a + 40; }')+'int o() { return OWN::h(1); }\n')
add('8-apart-inline-static',main_cpp=R('extern "C" inline int h() { static int n = 40; return ++n; }')+'int o();\nint main() { legacy::h(); return o(); }\n',b_cpp=O('extern "C" inline int h() { static int n = 40; return ++n; }')+'int o() { return OWN::h(); }\n')
add('8-apart-tmpl-arg',main_cpp=R(fdecl)+'template <int (*F)(int)> int cnt() { static int n; return ++n; }\nint o();\nint main() { cnt<&legacy::h>(); return o(); }\n',b_cpp=O(fdef)+'template <int (*F)(int)> int cnt() { static int n; return ++n; }\nint o() { return cnt<&OWN::h>(); }\n')
def run(D,cc,std,o):
    exe=f'{D}/x-{cc}-{std}-{o}'; srcs=sorted(f for f in os.listdir(D) if f.endswith('.cpp')); objs=[]
    for f in srcs:
        r=subprocess.run([CC[cc],f'-std=c++{std}',f'-O{o}','-w','-c',f,'-o',f'{exe}-{f}.o'],cwd=D,capture_output=True,text=True)
        if r.returncode: return 'NOBUILD',next((l for l in r.stderr.splitlines() if 'error' in l),r.stderr[:200])
        objs.append(f'{exe}-{f}.o')
    r=subprocess.run([CC[cc],'-o',exe]+objs,cwd=D,capture_output=True,text=True)
    if r.returncode: return 'NOLINK',next((l for l in r.stderr.splitlines() if 'undefined' in l or 'multiple' in l),r.stderr[:200])
    try: r=subprocess.run([exe],timeout=20)
    except subprocess.TimeoutExpired: return 'HANG',''
    return r.returncode,''
def cell(n):
    out={}
    for side,own in (('before','legacy'),('after','acme')):
        D=f'{S}/{n}/{side}'; os.makedirs(D,exist_ok=True)
        for f,s in P[n].items(): open(f'{D}/{f}','w').write(f'#define OWN {own}\n'+s)
        for cc,std,o in itertools.product(CC,(17,20,23),(0,2)): out[f'{side}/{cc}/{std}/O{o}']=run(D,cc,std,o)
    return n,out
if __name__=='__main__':
    g=sys.argv[1] if len(sys.argv)>1 else '*'
    names=[n for n in P if fnmatch.fnmatch(n,g)]
    res={}
    with ThreadPoolExecutor(6) as ex:
        for n,out in ex.map(cell,names):
            res[n]=out
            def col(side,cc):
                v={str(out[f'{side}/{cc}/{s}/O{o}'][0]) for s in (17,20,23) for o in (0,2)}
                return next(iter(v)) if len(v)==1 else ','.join(f'{s}O{o}={out[f"{side}/{cc}/{s}/O{o}"][0]}' for s in (17,20,23) for o in (0,2))
            b=[col('before',c) for c in CC]; a=[col('after',c) for c in CC]
            print(f'{n:34} {" | ".join(b):28} -> {" | ".join(a)}{"" if a==b else "   DIFF"}',flush=True)
    if g=='*': json.dump(res,open(S+'/all.json','w'))
