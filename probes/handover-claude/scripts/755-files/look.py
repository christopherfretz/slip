# look.py <builds> <stds> <modes> [filter regex]: the ten, the price programs, wrong twins, chains
import re,sys,os
k=open('$BUILD/755-scratch/keep.py').read(); r=open('$BUILD/755-scratch/rev.py').read(); r2=open('$BUILD/755-scratch/rev2.py').read()
pre,run=k.split("M={'engine'",1); run="M={'engine'"+run
exec(pre); ALL={('open-dep-own' if n=='open-dep-own' else n):v for n,v in P.items() if n.startswith('open-dep')}
i=r.index("P={}\nO="); j=r.index("exec(a+"); exec(r[i:j]); ALL.update({n:v for n,v in P.items() if n in('rev-two','price-own-adl','price-uninst','price-other','price-std')})
new=r2.split("new='''",1)[1].split("'''",1)[0].replace('\\\\n','\\n'); P={}; exec(new); ALL.update({n:v for n,v in P.items() if n!='price-udir'})
assert len(ALL)==12,(len(ALL),list(ALL))
U='struct U { int g() { return helper(5); } };'
hL='inline int helper(long i) { return 40; }'
G='template <class T> int helper(T) { return 80; }\n'   # a fallback outside the namespace, in the read-only header
call='legacy::V v; return legacy::K<int>{}.f(3) + v.v + legacy::U{}.g();'
hI='inline int helper(int i) { return i + 7; }'
T={}
# K is kept and names helper; helper is then held; a moved caller selects among what is left
T['tw-over-int']=(O,prog(1,mv(hT)+kept(K)+mv(hL+'\n'+V+'\n'+U),call))                     # overload declared after K moves: 5 (template) or 40 (long)
T['tw-over-uninst']=(O,prog(1,mv(hT)+kept(K)+mv(hL+'\n'+V+'\n'+U),'legacy::V v; return int(sizeof(legacy::K<int>)) + v.v + legacy::U{}.g();'))
T['tw-outer-int']=(O+G,prog(1,mv(hT)+kept(K)+mv(V+'\n'+U),call))                          # global fallback, more or less the same signature
T['tw-outer-two']=(O+G,prog(1,mv(hT+V+'\nstruct M { int m = 2; };')+kept(K)+mv(U),call))
UX='struct U { int g() { return helper(D{}); } };'
hD='inline int helper(const D& x) { return x.n; }'
DEP='namespace dep { struct B {}; template <class T> int helper(const T&) { return 70; } }\n'
KD='template <class T> struct K { int f(T t) { return helper(t); } };'
T['tw-adl-own']=(O+DEP,prog(1,mv('struct D : dep::B { int n = 6; };\n'+hD+V)+kept(KD)+mv(UX),'legacy::V v; return legacy::K<legacy::D>{}.f(legacy::D{}) + v.v + legacy::U{}.g();'))   # held overload loses to dep::helper by ADL
T['tw-adl-tmpl']=(O+DEP,prog(1,mv('struct D : dep::B { int n = 6; };\n'+hD+V)+kept(KD)+mv('template <class T> struct U { int g(T t) { return helper(t); } };'),'legacy::V v; return legacy::K<legacy::D>{}.f(legacy::D{}) + v.v + legacy::U<legacy::D>{}.g(legacy::D{});'))
T['tw-using-int']=(O,prog(1,mv(hT)+kept(K)+mv(hL+'\n'+V)+'namespace user { using legacy::helper; inline int g() { return helper(5); } }\n','legacy::V v; return legacy::K<int>{}.f(3) + v.v + user::g();'))
T['tw-detect-int']=(O,prog(1,mv(hT)+kept(K)+mv(V+'\ntemplate <class T> auto probe(T t, int) -> decltype(helper(t)) { return 3; }\ntemplate <class T> int probe(T, long) { return 90; }\nstruct U { int g() { return probe(5, 0); } };'),call))
T['tw-detect-own']=(O,prog(1,mv(X+hX)+kept(K)+mv(V+'\ntemplate <class T> auto probe(T t, int) -> decltype(helper(t)) { return 3; }\ntemplate <class T> int probe(T, long) { return 90; }\nstruct U { int g() { return probe(X{}, 0); } };'),'legacy::V v; return legacy::K<legacy::X>{}.f(legacy::X{}) + v.v + legacy::U{}.g();'))
T['tw-later-own']=(O,prog(1,mv('struct X { int n = 6; };\ntemplate <class T> int helper(const T&) { return 90; }')+kept(K)+mv('inline int helper(const X& x) { return x.n; }\n'+V),'legacy::V v; return legacy::K<legacy::X>{}.f(legacy::X{}) + v.v;'))  # the chosen one is declared after K, only ADL sees it
T['tw-base']=(O,prog(1,mv(hT+'\n'+hI)+kept(K)+mv(V+'\nstruct BB { int helper(long) { return 60; } };\nstruct U { int g() { return helper(5); } };'),call))
def chain(n):
    hs='\n'.join(f'template <class T> int h{i}(T t) {{ return '+(f'h{i+1}(t)' if i<n else 'int(sizeof(t)) + 1')+'; }' for i in range(n,0,-1))
    return (O,prog(1,mv(hs+'\n'+V)+kept('template <class T> struct K { int f(T t) { return h1(t); } };'),'legacy::V v; return legacy::K<int>{}.f(3) + v.v;'))
C={f'ch-{n}':chain(n) for n in(2,5,19,38,39,40,41,45)}
P={**ALL,**T,**C}
only=re.compile(sys.argv[4] if len(sys.argv)>4 else '.'); P={n:v for n,v in P.items() if only.search(n)}
S['look']='$BUILD/755-scratch/slip-look'
body=run.replace("('clang++-19','g++-13')","('clang++-19','g++-13','g++-14')").replace('w/keep/','w/look/')
modes=sys.argv[3].split(',')
body=body.replace("for m,a in M.items():","for m,a in M.items():\n    if m not in modes: continue").replace("only=os.environ.get('ONLY')","only=None")
if os.environ.get('SHOW'): 
    for n,v in P.items(): print('==',n); print(v[0]); print(v[1])
    sys.exit()
exec(body)
