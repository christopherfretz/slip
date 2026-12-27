# progs.py <slip> [-s 17,20,23] [names]: block-scope using-declaration in a template of the destination; engine, closed world
import subprocess,os,json,shutil,sys
a=sys.argv[1:]; EXE=a.pop(0); S=['17','20','23']
if a and a[0]=='-s': a.pop(0); S=a.pop(0).split(',')
W=f'$BUILD/f7/hv/w-{os.path.basename(EXE)}'; env=dict(os.environ,SLIP_HARNESS='1')
FULL='''#pragma once
namespace acme {
struct Code { int c; constexpr Code(int v) : c(v) {} };
struct Raw { int r = 5; constexpr operator Code() const { return Code(r); } };
constexpr int hash_value(const Code &) { return 1; }
constexpr int hash_value(const char *) { return 4; }
%s
}
'''
USE='using ::acme::hash_value;'
BODY='template <class T> constexpr int combine(const T &v) { %s return hash_value(v); }'
OWN='#pragma once\n#include "dep/h.h"\nnamespace legacy {\nstruct Token { int t; };\n%s\n}\n'
RIGHT='constexpr int hash_value(const Token &) { return 2; }'
SEL='template <class T> constexpr int hash_value(const T &) { return 2; }'
MAIN='#include "own/t.h"\nint main() { constexpr int k = acme::combine(acme::Code(3)) * 100 + acme::combine(acme::Raw{}) * 10; legacy::Token t{7}; return k + acme::combine(t); }\n'
def fs(body,own,main=MAIN,dep=FULL): return {'dep/h.h':dep%body,'own/t.h':OWN%own,'own/m.cpp':main}
P={
 'right': fs(BODY%USE,RIGHT),
 'wrong-selected': fs(BODY%USE,RIGHT+'\n'+SEL),
 'lambda': fs('template <class T> constexpr int combine(const T &v) { %s return [&] { return hash_value(v); }(); }'%USE,RIGHT),
 'lambda-wrong': fs('template <class T> constexpr int combine(const T &v) { %s return [&] { return hash_value(v); }(); }'%USE,RIGHT+'\n'+SEL),
 'local-class': fs('template <class T> int combine(const T &v) { %s struct L { static int f(const T &x) { return hash_value(x); } }; return L::f(v); }'%USE,RIGHT,MAIN.replace('constexpr int k','int k')),
 'local-class-wrong': fs('template <class T> int combine(const T &v) { %s struct L { static int f(const T &x) { return hash_value(x); } }; return L::f(v); }'%USE,RIGHT+'\n'+SEL,MAIN.replace('constexpr int k','int k')),
 'two-usings': fs('constexpr int twist(const Code &) { return 0; }\ntemplate <class T> constexpr int combine(const T &v) { %s using ::acme::twist; return hash_value(v) + twist(Code(1)); }'%USE,RIGHT+'\nconstexpr int twist(const Token &) { return 3; }'),
 'no-using': fs(BODY%'',RIGHT),
 'ns-scope-using': fs('namespace in { using ::acme::hash_value; '+BODY%''+' }\nusing in::combine;',RIGHT),
 'empty-dest': {'own/t.h':'#pragma once\nnamespace legacy {\nstruct Code { int c; };\nstruct Token { int t; };\nconstexpr int hash_value(const Code &) { return 1; }\ntemplate <class T> constexpr int combine(const T &v) { using ::legacy::hash_value; return hash_value(v); }\nconstexpr int hash_value(const Token &) { return 2; }\n}\n','own/m.cpp':'#include "own/t.h"\nint main() { return legacy::combine(legacy::Code{1}) * 10 + legacy::combine(legacy::Token{2}); }\n','dep/h.h':'#pragma once\n'},
}
def run(n,f,s,flags=('--judged-control','--judge-rounds','30')):
    d=f'{W}/{n}-{s}'; shutil.rmtree(d,ignore_errors=True); r=d+'/s'
    for p,t in f.items(): os.makedirs(os.path.dirname(r+'/'+p),exist_ok=True); open(r+'/'+p,'w').write(t)
    c=[p for p in f if p.endswith('.cpp')]
    json.dump([{'directory':r,'file':p,'arguments':['clang++-19','-std=c++'+s,'-I.','-c',p,'-o',p.replace('/','_')+'.o']} for p in c],open(d+'/cdb.json','w'))
    def v(x):
        o=[]
        for cc in ('g++-13','clang++-19'):
            q=subprocess.run([cc,'-std=c++'+s,'-w','-I.',*c,'-o','a'],cwd=x,capture_output=True,text=True)
            o.append(str(subprocess.run([x+'/a']).returncode) if q.returncode==0 else 'ERR '+next((l for l in q.stderr.splitlines() if 'error' in l),'')[:110])
        return '/'.join(o)
    pre=v(r); m=d+'/moved'; shutil.copytree(r,m)
    for p in f:
        if p.startswith('own/'): t=open(m+'/'+p).read().replace('legacy','acme'); open(m+'/'+p,'w').write(t)
    hand=v(m)
    o=subprocess.run([EXE,'migrate','run','--closed-world','--placement-assumptions','--db',d+'/cdb.json','--from','legacy','--to','acme','--owned',r+'/own','--readonly',r+'/dep','--store',d+'/st','-j','2','--patch',d+'/p','--summary',d+'/q','--relative-to',r,*flags],capture_output=True,text=True,env=env)
    open(d+'/out','w').write(o.stdout+o.stderr); p=open(d+'/p').read() if os.path.exists(d+'/p') else ''; img='-'
    if p: shutil.copytree(r,d+'/i'); subprocess.run(['patch','-p0','-s'],cwd=d+'/i',input=p,text=True); img=v(d+'/i')
    q=json.load(open(d+'/q')) if os.path.exists(d+'/q') else {}; rej=set()
    for R in q.get('rounds',[]):
        jc=((R.get('site_ladders') or {}).get('judged_control') or {})
        for st in jc.get('stays',[])+[jc]:
            for x in (st.get('unpublished') or {}).get('readers',[]):
                for y in x['rows']:
                    e=y.get('evidence') or y.get('detail') or {}; pp=(e.get('post') or {}) if isinstance(e,dict) else {}
                    rej.add(f"{y['reason']}:{e.get('kind') or e.get('message','')[:60] if isinstance(e,dict) else e}@{(pp.get('path') or pp.get('file') or '').split('/')[-1]}:{pp.get('line','')}")
    print(f"{n:18} c++{s} rc {o.returncode} {q.get('stop_reason')} movers {(q.get('rounds') or [{}])[-1].get('movers')} | value {pre} hand-moved {hand} published {img if p else 'NOTHING'} | {sorted(rej)}",flush=True)
if __name__=='__main__':
    for n,f in P.items():
        if not a or n in a:
            for s in S: run(n,f,s)
