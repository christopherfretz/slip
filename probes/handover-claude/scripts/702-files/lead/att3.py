import subprocess,json,pathlib,shutil,os
BIN={'main':'$BUILD/target/main-01ba21a98e/release/slip','702':'$BUILD/702-scratch/slip-b4'}
OP='#define OPEN namespace legacy\n'
B='namespace legacy { namespace { int f(long) { return 1; } } }\nint g() { return legacy::f(0L); }\n'
M=OP+'OPEN { namespace { int f(long) { return 3; } } }\nint g();\nint main() { return legacy::f(0L) + g(); }\n'
P={
'dest has a better f':({'d.h':'#pragma once\nnamespace acme { inline int f(int) { return 40; } }\n'},{'m.cpp':M,'b.cpp':'#include "dep/d.h"\nnamespace legacy { namespace { int f(long) { return 1; } } }\nint g() { return legacy::f(0); }\n'}),
'dest template steals':({'d.h':'#pragma once\nnamespace acme { template<class T> int f(T) { return 40; } }\n'},{'m.cpp':M,'b.cpp':'#include "dep/d.h"\nnamespace legacy { namespace { int f(long) { return 1; } } }\nint g() { return legacy::f(0); }\n'}),
'overload stays behind':({'d.h':'#pragma once\nnamespace legacy { inline int f(int) { return 1; } }\n'},{'m.cpp':M,'b.cpp':'#include "dep/d.h"\nnamespace legacy { namespace { int f(long) { return 40; } } }\nint g() { return legacy::f(0) + (legacy::f(0L) == 40 ? 0 : 90); }\n'}),
'sizeof through a macro':({'d.h':'#pragma once\nnamespace acme { struct Big { char a[40]; }; inline Big f(int) { return {}; } }\n'},{'m.cpp':M,'b.cpp':'#include "dep/d.h"\nnamespace legacy { namespace { char f(long) { return 1; } } }\nint g() { return sizeof(legacy::f(0)) + 0 * legacy::f(0L); }\n'}),
'body calls a stayer':({'d.h':'#pragma once\nnamespace legacy { inline int k(int) { return 1; } }\nnamespace acme { inline int k(long) { return 40; } }\n'},{'m.cpp':M,'b.cpp':'#include "dep/d.h"\nnamespace legacy { namespace { int f(long) { return k(0); } } }\nint g() { return legacy::f(0L); }\n'}),
}
def val(q,c,s,f):
    r=subprocess.run([*c,'-w','-std=c++'+s,'-I.',*f,'-o','x'],cwd=q,capture_output=True,text=True)
    return 'nb' if r.returncode else str(subprocess.run(['./x'],cwd=q).returncode)
CC=[['clang++-19'],['g++-13'],['g++-14']]
for n,(dep,f) in P.items():
  for s in ('20','23'):
    for bn,S in BIN.items():
     for mn,mf in (('engine',['--judged-control','--judge-rounds','40']),('ladders',['--site-ladders','--judge-rounds','20']),('ordinary',[])):
        w=pathlib.Path('$BUILD/scratch/v702/att/w'); shutil.rmtree(w,ignore_errors=True); q=w/'own'; (q/'dep').mkdir(parents=True); (w/'pol').write_text('')
        for k,v in dep.items(): (q/'dep'/k).write_text(v)
        for k,v in f.items(): (q/k).write_text(v)
        a=[val(q,c,s,f) for c in CC]
        (w/'cdb.json').write_text(json.dumps([dict(directory=str(q),file=k,arguments=['clang++-19','-std=c++'+s,'-I'+str(q),'-c',k]) for k in f]))
        env={**os.environ,'SLIP_HARNESS':'1'}; R=lambda *x: subprocess.run([S,*x],cwd=w,capture_output=True,text=True,env=env)
        R('migrate','run','--closed-world','--from','legacy','--to','acme','-j','2',*mf,'--db','cdb.json','--owned','own','--readonly','own/dep','--store','st','--policy','pol','--patch','p','--summary','q','--declared','decl','--relative-to',str(w))
        d=json.loads((w/'q').read_text()); pt=(w/'p').read_text() if (w/'p').exists() else ''
        if pt.strip():
            R('parse','--plan',d['plan'],'--store','st','--owned','own','-j','2')
            v=R('verify','--round','1','-j','2','--plan',d['plan'],'--overlay',d['overlay'],'--store','st','--declared','decl').stdout
            ov=[l for l in v.splitlines() if l.startswith(('outcome_verdict','agreement rules','verdict'))]
            files=sorted({l[4:].split('\t')[0] for l in pt.splitlines() if l.startswith('+++')})
            subprocess.run(['patch','-p0','-s','-i','p'],cwd=w); b=[val(q,c,s,f) for c in CC]
            print(f"{'*** ' if a!=b else ''}{n} | {s} {bn} {mn} | {'/'.join(a)} -> {'/'.join(b)} | {files} | {ov}",flush=True)
        else: print(f"{n} | {s} {bn} {mn} | {'/'.join(a)} | nothing {d['stop_reason']}",flush=True)
