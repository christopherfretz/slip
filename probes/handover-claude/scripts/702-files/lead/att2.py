import subprocess,json,pathlib,shutil,os
BIN={'main':'$BUILD/target/main-01ba21a98e/release/slip','702':'$BUILD/702-scratch/slip-b4'}
OP='#define OPEN namespace legacy\n'
B='namespace legacy { namespace { int f(long) { return 1; } } }\nint g() { return legacy::f(0L); }\n'
P={
# same key, two files, no lookup matter: the plain form
'plain two files':({}, {'m.cpp':OP+'OPEN { namespace { int f(long) { return 3; } } }\nint g();\nint main() { return legacy::f(0L) + g(); }\n','b.cpp':B}),
# f declared in a read-only file, defined in m.cpp; b.cpp has its own
'dep declares, m defines':({'dep.h':'#pragma once\nnamespace legacy { namespace { int f(long); } }\n'}, {'m.cpp':'#include "dep/dep.h"\nnamespace legacy { namespace { int f(long) { return 3; } } }\nint g();\nint main() { return legacy::f(0L) + g(); }\n','b.cpp':B}),
# a weaker overload catches the call when the definition leaves
'overload catches':({'dep.h':'#pragma once\nnamespace legacy { namespace { inline int f(...) { return 40; } } }\n'}, {'m.cpp':'#include "dep/dep.h"\n'+OP+'OPEN { namespace { int f(long) { return 3; } } }\nnamespace legacy { inline int go() { return f(0L); } }\nint g();\nint main() { return legacy::go() + g(); }\n','b.cpp':'#include "dep/dep.h"\n'+B}),
'b sees overload':({'dep.h':'#pragma once\nnamespace legacy { namespace { inline int f(...) { return 40; } } }\n#define CALL() f(0L)\n'}, {'m.cpp':OP+'OPEN { namespace { int f(long) { return 3; } } }\nint g();\nint main() { return legacy::f(0L) + g(); }\n','b.cpp':'#include "dep/dep.h"\nnamespace legacy { namespace { int f(long) { return 1; } } }\nnamespace legacy { int go() { return CALL(); } }\nint g() { return legacy::go(); }\n'}),
'b redeclares through macro':({}, {'m.cpp':OP+'OPEN { namespace { int f(long) { return 3; } } }\nint g();\nint main() { return legacy::f(0L) + g(); }\n','b.cpp':OP+'OPEN { namespace { int f(long); int f(...) { return 40; } } }\nnamespace legacy { namespace { int f(long) { return 1; } } }\nint g() { return legacy::f(0L); }\n'}),
'static function':({}, {'m.cpp':OP+'OPEN { static int f(long) { return 3; } }\nint g();\nint main() { return legacy::f(0L) + g(); }\n','b.cpp':'namespace legacy { static int f(long) { return 1; } }\nint g() { return legacy::f(0L); }\n'}),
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
