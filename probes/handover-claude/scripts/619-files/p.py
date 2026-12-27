import sys,os,json,subprocess,shutil
S=os.environ.get('SLIP','$BUILD/619-scratch/a/slip-tc'); STD=os.environ.get('STD','c++20')
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','SLIP_JOBSERVER_FIFO','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
H='template <class T, class U> struct dep_s { using type = U; };\ntemplate <class T, class U> using dep_t = typename dep_s<T, U>::type;\n'
SM=('inline int n = 7;\ntemplate <class T> struct St { static int v; };\ntemplate <class T> int St<T>::v = (n = sizeof(T) == 4 ? 50 : 7);\ntemplate <class T> struct K { static constexpr int *p = &St<dep_t<T, long>>::v; char c[p ? 1 : 2]; };\n','int *pa = &St<int>::v; int *pb = &St<long>::v; int z = sizeof(K<int>);\nint main() { return n; }\n')
VT=('inline int n = 7;\ntemplate <class T> int vt = (n = sizeof(T) == 4 ? 50 : 7);\ntemplate <class T> auto touch() { return &vt<T>; }\ntemplate <class T> struct K { char c[sizeof(touch<dep_t<T, long>>())]; };\n','int *pa = &vt<int>; int *pb = &vt<long>; int z = sizeof(K<int>);\nint main() { return n; }\n')
F='!(requires (T t) { hit(t); } && T::nope) || (sizeof(T) > 0)'
BX='template <class T> struct Bx { };\nint hit(...); int hit(const Bx<int>&);\n'
C={
'direct':'template <class T> concept C = '+F+';',
'nested':'template <class T> concept In = '+F+';\ntemplate <class T> concept C = requires { requires In<T>; };',
'nested2':'template <class T> concept In = '+F+';\ntemplate <class T> concept Mid = requires { requires In<T>; };\ntemplate <class T> concept C = requires { requires Mid<T>; };',
'varinit':'template <class T> constexpr bool V = '+F+';\ntemplate <class T> concept C = V<T>;',
'constexpr':'template <class T> constexpr bool fn() { return '+F+'; }\ntemplate <class T> concept C = fn<T>();',
'conceptvar':'template <class T> concept In = '+F+';\ntemplate <class T> constexpr bool V = In<T>;\ntemplate <class T> concept C = V<T>;',
'found':BX+'template <class T> constexpr bool V = requires (T t) { hit(t); };\ntemplate <class T> concept C = sizeof(T) > 0 && V<T>;',
'found-direct':BX+'template <class T> concept C = requires (T t) { hit(t); };',
'found-nested':BX+'template <class T> concept In = requires (T t) { hit(t); };\ntemplate <class T> concept C = requires { requires In<T>; };',
}
X='template <class T> T &&dv();\n'
C.update({
'da-found':X+BX+'template <class T, int N = sizeof(hit(dv<T>()))> struct DA { int x; };\ntemplate <class T> concept C = sizeof(DA<T>) == 4;',
'da17':X+BX+'template <class T, int N = sizeof(hit(dv<T>()))> struct DA { int x; };\ntemplate <class T> constexpr bool C = sizeof(DA<T>) == 4;',
'alias17':X+BX+'template <int N> struct I { int x; };\ntemplate <class T> using AL = I<sizeof(hit(dv<T>()))>;\ntemplate <class T> constexpr bool C = sizeof(AL<T>) == 4;',
'partial17':X+BX+'template <class...> struct vt_ { using type = void; };\ntemplate <class T, class = void> struct PS { char x; };\ntemplate <class T> struct PS<T, typename vt_<decltype(hit(dv<T>()))>::type> { int x; };\ntemplate <class T> constexpr bool C = sizeof(PS<T>) == 4;',
'base17':X+BX+'template <int N> struct I { int x; };\ntemplate <class T> struct BC : I<sizeof(hit(dv<T>()))> { };\ntemplate <class T> constexpr bool C = sizeof(BC<T>) == 4;',
'nttp17':X+BX+'template <class T, decltype(hit(dv<T>())) N = 0> struct NT { int x; };\ntemplate <class T> constexpr bool C = sizeof(NT<T>) == 4;',
})
def run(name,prog,keep):
    b,m=dict(SM=SM,VT=VT)[prog]; d=f'$BUILD/619-scratch/del/w/{prog}-{name}-{STD}'; shutil.rmtree(d,ignore_errors=True)
    for x in('s','post','dep'): os.makedirs(d+'/'+x)
    open(d+'/dep/d.h','w').write(H+b+C[name]+'\nnamespace legacy { }\nnamespace acme { inline constexpr int hit(const K<int>&) { return 1; } }\n')
    # the struct moves; its associated namespace gains acme::hit
    pre='#include "d.h"\nnamespace legacy { struct E { int v; }; }\nstatic_assert(C<legacy::E>);\n'+m
    for x,t in(('s',pre),('post',pre.replace('legacy','acme'))): open(f'{d}/{x}/m.cpp','w').write(t)
    v=[]
    for cc in('clang++-19','g++-14'):
        for x in('s','post'):
            r=subprocess.run([cc,'-w','-std='+STD,'-I'+d+'/dep',f'{d}/{x}/m.cpp','-o',f'{d}/{x}.out'],capture_output=True,text=True); v.append(subprocess.run([f'{d}/{x}.out']).returncode if r.returncode==0 else 'CE '+r.stderr[:150])
    json.dump([{'directory':d+'/s','file':'m.cpp','arguments':['clang++','-std='+STD,'-I'+d+'/dep','-c','m.cpp']}],open(d+'/cdb.json','w')); open(d+'/rule','w').write('relocate legacy => :: acme\n')
    r=lambda *a: subprocess.run([S,*a],cwd=d,env=env,capture_output=True,text=True,errors='replace')
    pl=next((l.split()[1] for l in r('plan','-j','1','--db','cdb.json','--store','st').stdout.splitlines() if l.startswith('plan ')),'?')
    r('parse','-j','1','--plan',pl,'--store','st'); im=['--root',d+'/s','--post',d+'/post']
    r('declare','--plan',pl,'--store','st','--from','rule','--out','decl','--owned','s','--readonly','dep',*im)
    o=r('verify','-j','1','--plan',pl,'--store','st',*im,'--declared','decl','--report','r.json','--findings','200')
    print('==',prog,name,STD,v)
    try: j=json.load(open(d+'/r.json'))
    except Exception: print(o.stdout[-300:],o.stderr[-600:]); return
    print('  ',j['verdict'],'by outcome' if j['observers'].get('verified_by_outcome') else 'refused')
    for g in j['findings']['groups']: print('    ',g['kind'],(g.get('cause') or '')[:44],g['name'][:90],'EQ' if g.get('pre')==g.get('post') else 'DIFF')
    print('    ',[l for l in o.stdout.splitlines() if l.startswith('not_waived')])
    if not keep: shutil.rmtree(d)
if __name__=='__main__':
    for p in sys.argv[1].split(','):
        for n in sys.argv[2].split(',') if len(sys.argv)>2 else C: run(n,p,os.environ.get('KEEP'))
