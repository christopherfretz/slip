import json,subprocess,os,re,shutil
os.environ['SLIP_HARNESS']='1'
for v in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO'): os.environ.pop(v,None)
B={'main':'$BUILD/results/slip-main-778508034c','port':'$BUILD/802-scratch/bin/slip-802trial'}
H='''struct Tag { friend constexpr int flag(Tag); };
template <int I> struct Inj { int v = I; friend constexpr int flag(Tag) { return 1; } };
template <int> struct K { };
template <class X, class = K<1>> struct Def { static constexpr int v = 0; };
template <class X> struct Def<X, K<flag(X{})>> { static constexpr int v = 1; };
'''
V={'template':('template <int I> inline T vt = Inj<I>{}.v;\n','vt<1>'),'inline':('template <int I> struct N { static inline T m = Inj<I>{}.v; };\n','N<1>::m'),'out-of-class':('template <int I> struct N { static T m; };\ntemplate <int I> T N<I>::m = Inj<I>{}.v;\n','N<1>::m')}
P={'argument':'int w(int x = X);\n','initializer':'struct S { int h = X; };\n','template-argument':'template <class U> int w(U, int x = X);\n','local':'inline void w() { struct S { int h = X; }; }\n'}
READ='int k = Def<Tag>::v;\n'; MAIN='int main() { return 7 + 43 * k; }\n'
def sh(a,cwd): return subprocess.run(a,cwd=cwd,capture_output=True,text=True,timeout=100)
progs={}
for ty in('int','const int'):
    for v,(d,n) in V.items():
        for p,t in P.items():
            a=t.replace('X',n); 
            progs[f"{'const' if 'const' in ty else 'plain'}-{v}-{p}"]=(H+d.replace('T',ty,1) if v!='out-of-class' else H+d.replace('static T','static '+ty).replace('> T N','> '+ty+' N'),
              'namespace legacy { struct E { int v; }; }\n'+a+READ+MAIN,'namespace acme { struct E { int v; }; }\n'+READ+a+MAIN,
              # the same order kept: only the namespace moves
              'namespace acme { struct E { int v; }; }\n'+a+READ+MAIN)
D='$BUILD/802-scratch/fl/one/w'; shutil.rmtree(D,ignore_errors=True)
for x in('s','post','dep','keep'): os.makedirs(D+'/'+x)
import sys
STD=sys.argv[1] if len(sys.argv)>1 else 'c++20'
db=[]
for n,(h,a,b,k) in progs.items():
    open(f'{D}/dep/{n}.h','w').write(h)
    for d,t in(('s',a),('post',b),('keep',k)): open(f'{D}/{d}/{n}.cpp','w').write(f'#include "{n}.h"\n'+t)
    db.append({'directory':D+'/s','file':n+'.cpp','command':f'clang++ -std={STD} -I{D}/dep -c {n}.cpp'})
json.dump(db,open(D+'/cdb.json','w')); open(D+'/r.txt','w').write('relocate legacy => :: acme\n')
val={}
for n in progs:
    for c in('g++-13','clang++-19'):
        r=[]
        for d in('s','post','keep'):
            o=sh([c,'-w','-std='+STD,'-I../dep',n+'.cpp','-o',f'../{n}.x'],f'{D}/{d}')
            r.append(sh([f'{D}/{n}.x'],D).returncode if o.returncode==0 else 'ERR')
        val[n,c]=r
said={}
for post in('post','keep'):
  for b,s in B.items():
    st=f'st-{post}-{b}'
    o=sh([s]+f'parse --db cdb.json --store {st} -j 4'.split(),D); m=re.search(r'^plan (\S+)',o.stdout,re.M)[1]
    im=['--root',D+'/s','--post',D+'/'+post]
    d=sh([s]+f'declare --plan {m} --store {st} --from r.txt --out {st}.decl --owned s --readonly dep'.split()+im,D); assert d.returncode==0,d.stderr
    sh([s]+f'verify --plan {m} --store {st} -j 4 --declared {st}.decl --limit 1000 --report {st}.json'.split()+im,D)
    r=json.load(open(f'{D}/{st}.json')); nv={q['main'].split('/')[-1][:-4]:'refused '+','.join(w['cause'] for w in q.get('not_waived',[])) for q in r.get('not_verified',[])}
    bo={q['main'].split('/')[-1][:-4] for q in r.get('verified_by_outcome',[])}
    for n in progs: said[n,post,b]='BY OUTCOME' if n in bo else nv.get(n,'VERIFIED')
for n in progs: print(n,'| reordered: g++13',val[n,'g++-13'][:2],'clang19',val[n,'clang++-19'][:2],'main:',said[n,'post','main'],'port:',said[n,'post','port'],'| order kept: g++13',val[n,'g++-13'][2],'main:',said[n,'keep','main'],'port:',said[n,'keep','port'])
