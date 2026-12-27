# t_p.py: does the judge ever read a header from a PCH or a module file? (P0 forced -include, P1 the same with pre.h.pch beside it, P2 -include-pch, P3 header unit, P4 -fmodules)
import os,json,shutil,subprocess,sys
from run import BIN,MODES,S,env
src={'m.cpp':'namespace legacy { int f(S s) { return s.v; }\nint g() { return 2; } }\nint main() { return legacy::f({}) + legacy::g(); }\n'}
pre='#pragma once\n#include "dep.h"\nnamespace legacy { struct S : TYPE() {}; }\n'
dep='#pragma once\nnamespace legacy { struct Only { int v = 1; }; }\n#define TYPE() Only\n'
def go(name,args,mk=None,std='c++20',m='engine',main=None,allow=()):
    d=f'{S}seeds/{name}/{std}-{m}'; shutil.rmtree(d,ignore_errors=True); w=d+'/w'
    for s,F in(('src',{**src,'pre.h':pre,**({'m.cpp':main} if main else {})}),('dep',{'dep.h':dep})):
        os.makedirs(f'{w}/{s}'); [open(f'{w}/{s}/{f}','w').write(t) for f,t in F.items()]
    inc=['-std='+std,'-I',w+'/dep','-I',w+'/src']; A=[a.replace('@',w) for a in args]
    if mk: q=subprocess.run(['clang++-19',*inc,*[a.replace('@',w) for a in mk]],capture_output=True,text=True); print('  made',q.returncode,q.stderr[:200])
    q=subprocess.run(['clang++-19',*inc,*A,'-fsyntax-only',w+'/src/m.cpp'],capture_output=True,text=True)
    json.dump([{'directory':w,'file':w+'/src/m.cpp','arguments':['clang++-19',*inc,*A,'-c',w+'/src/m.cpp']}],open(d+'/db.json','w')); open(d+'/policy','w').write('')
    r=subprocess.run(['nice','-n','10',BIN,'migrate','run','--from','legacy','--to','acme','-j','1','--closed-world','--placement-assumptions',*MODES[m],'--db',d+'/db.json','--policy',d+'/policy','--owned',w+'/src','--readonly',w+'/dep','--store',d+'/store','--summary',d+'/summary.json','--patch',d+'/p','--vfs',d+'/v','--declared',d+'/declared',*allow],capture_output=True,text=True,env=env)
    s=json.load(open(d+'/summary.json')) if os.path.exists(d+'/summary.json') else {}
    c=((s.get('rounds') or [{}])[0].get('site_ladders') or {}).get('judged_control') or {}
    print(name,std,m,'clang',q.returncode,'| slip rc',r.returncode,s.get('stop_reason'),'moved',s.get('stayer_census',{}).get('movers'),'judged',c.get('judgments'),[[(u['name'],u['reason']) for u in x['units']] for x in c.get('stays') or []],'|',(r.stderr+r.stdout).replace(w,'')[:500].replace('\n',' / '))
if __name__=='__main__':
    for std in ('c++17','c++20','c++23'):
        go('P0',['-include','@/src/pre.h'],std=std)
        go('P1',['-include','@/src/pre.h'],['-x','c++-header','@/src/pre.h','-o','@/src/pre.h.pch'],std=std)
        go('P1u',['-include','@/src/pre.h'],['-x','c++-header','@/src/pre.h','-o','@/src/pre.h.pch'],std=std,allow=['--allow-unparsed'])
        go('P2',['-include-pch','@/pre.pch'],['-x','c++-header','@/src/pre.h','-o','@/pre.pch'],std=std)
        if std!='c++17': go('P3',['-fmodule-file=@/pre.pcm'],['-fmodule-header=user','-x','c++-user-header','@/src/pre.h','-o','@/pre.pcm'],std=std,main='import "pre.h";\n'+src['m.cpp'])
        go('P4',['-fmodules','-fmodules-cache-path=@/mc'],std=std,main='#include "pre.h"\n'+src['m.cpp'])
