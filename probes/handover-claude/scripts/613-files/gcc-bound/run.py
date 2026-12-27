#!/usr/bin/env python3
"""run.py <label> <slip> <flags...> -- <prog...>: dep/dep.h is read-only, src/ is owned"""
STD=__import__('os').environ.get('STD','c++20')
import sys,os,subprocess,json,shutil
L,S=sys.argv[1:3]; i=sys.argv.index('--'); F=sys.argv[3:i]; N=sys.argv[i+1:]

C='struct X { explicit constexpr X() {} };\nstruct Y {};\n'
DEP=C+'namespace mason { constexpr int k(X, int) { return 9; } }\n' if not os.environ.get('NOK') else C+'namespace mason { constexpr int z(X, int) { return 9; } }\n'
OWN='#include "dep.h"\nnamespace llvm { inline int f() { return 0; } }\nconstexpr int k(Y, int) { return 7; }\n'
R='[](auto x) { using namespace llvm; if constexpr (requires { k({}, x); }) return 7; else return 50; }(0)'
SF='[] { using namespace llvm; auto t = [](auto x) -> decltype(k({}, x), char()) { return 0; }; return can<decltype(t)>(0); }()'
CAN='template <class T> T&& dv();\ntemplate <class F, class = decltype(dv<F>()(0))> constexpr int can(int) { return 7; }\ntemplate <class F> constexpr int can(long) { return 50; }\n'
M='int main() { return g() + llvm::f(); }\n'
P={
'req_bound':{'m.cpp':OWN+'int g() { char a[('+R+')]; return sizeof a; }\n'+M},
'req_var':{'m.cpp':OWN+'int g() { constexpr int a = '+R+'; return a; }\n'+M},
'sfi_bound':{'m.cpp':OWN+CAN+'int g() { constexpr int n = 0; char a[('+SF+')]; return sizeof a + n; }\n'+M},
'sfi_var':{'m.cpp':OWN+CAN+'int g() { constexpr int a = '+SF+'; return a; }\n'+M},
# control: moves, both compilers agree
'ctl':{'m.cpp':OWN+'int g() { using namespace llvm; return 7 + f(); }\n'+M},
}
for n in N:
    W=f'$BUILD/613-scratch/gccrun/w/{L}-{n}'; shutil.rmtree(W,ignore_errors=True); os.makedirs(W+'/src'); os.makedirs(W+'/dep'); os.chdir(W)
    open('dep/dep.h','w').write(DEP)
    for f,t in P[n].items(): open('src/'+f,'w').write(t)
    json.dump([{'directory':W+'/src','file':f'{W}/src/{f}','arguments':['clang++-19','-std='+STD+'',f'-I{W}/dep','-c',f'{W}/src/{f}']} for f in P[n] if f.endswith('.cpp')],open('cdb.json','w'))
    def value(o,*x):
        r=subprocess.run(['clang++-19','-w','-std='+STD+'','-Idep',*x,*['src/'+f for f in P[n] if f.endswith('.cpp')],'-o',o],capture_output=True,text=True)
        return subprocess.run(['./'+o]).returncode if r.returncode==0 else 'COMPILE '+r.stderr[:200]
    b=value('pre')
    r=subprocess.run(['timeout','300',S,'migrate','run','--from','llvm','--to','mason','-j','1',*F,'--db','cdb.json','--owned','src','--closed-world','--store','store','--summary','s.json','--relative-to','src','--patch','p','--vfs','v.json'],capture_output=True,text=True,env={**os.environ,'SLIP_HARNESS':'1'})
    open('out.txt','w').write(r.stdout+r.stderr)
    pub=os.path.exists('p') and os.path.getsize('p')>0
    a=value('post','-ivfsoverlay','v.json') if pub else '-'
    try: s=json.load(open('s.json')); c=s.get('stayer_census') or {}; d=f"stop={s.get('stop_reason')} moved={c.get('movers')} stay={c.get('stayers')}"
    except Exception as e: d='no summary'; s={}
    fz=[(os.path.basename(u['main_path']),u.get('frozen'),u.get('refusal_reasons')) for u in s.get('units',[])]
    def gv(o,root):
        r=subprocess.run(['g++-14','-w','-std='+STD,'-Idep',*[root+'/'+f for f in P[n] if f.endswith('.cpp')],'-o',o],capture_output=True,text=True)
        return subprocess.run(['./'+o]).returncode if r.returncode==0 else 'COMPILE '+r.stderr[:200]
    gb=gv('gpre','src'); ga='-'
    if pub:
        shutil.copytree('src','img/src'); q=subprocess.run(['patch','-p1','-d','img/src','-i',W+'/p'],capture_output=True,text=True)
        ga=gv('gpost','img/src') if q.returncode==0 else 'PATCH '+q.stdout+q.stderr
    print(f'   {STD} g++14 before={gb} after={ga}')
    print(f'{n:14} {L} exit={r.returncode} before={b} after={a} {d} {fz}',flush=True)
    last=[l for l in (r.stdout+r.stderr).splitlines() if l.strip()]
    if r.returncode or not pub: print('      ',' | '.join(x[:260] for x in last[-3:]),flush=True)
