import subprocess,os,json,shutil,sys
W=os.getcwd()
B={'main':('$BUILD/target/main-01ba21a98e/release/slip',['--closed-world']),'710':('$BUILD/target/710/debug/slip',[])}
SHARED='''#ifndef SHARED_H
#define SHARED_H
#ifdef __cplusplus
extern "C" {
#endif
int shared_c(int);
#ifdef __cplusplus
}
namespace legacy { struct S { int v; }; inline int f(S s) { return s.v; } }
#endif
#endif
'''
BASE={'own/shared.h':SHARED,
 'own/m.cpp':'#include "shared.h"\n#ifdef __STRICT_ANSI__\n#error strict\n#endif\n#if __cplusplus <= 202002L\n#error std\n#endif\nnamespace legacy { int g() { return f(S{4}); } }\nint main() { return legacy::g() + shared_c(3); }\n',
 'own/c.c':'#include "shared.h"\nint shared_c(int class) { return class; }\n',
 'own/x.f90':'program x\nend program x\n','dep/keep.h':'\n'}
SKIP=dict(BASE); SKIP['dep/dep.h']='#pragma once\n#if DEP_USES_OWN\n#include "own/shared.h"\n#endif\nnamespace dep { inline int k() { return 0; } }\n'
SKIP['own/m.cpp']='#include "shared.h"\n#include "dep/dep.h"\nnamespace legacy { int g() { return f(S{4}); } }\nint main() { return legacy::g() + shared_c(3) + dep::k(); }\n'
def entries(root,which):
    fd='own' if os.path.exists(root+'/own/x.f90') else 'other'
    A={'cpp':('own/m.cpp',['g++','-std=gnu++23']),'c':('own/c.c',['gcc']),'f':(fd+'/x.f90',['gfortran','-std=legacy'])}
    return [{'directory':root,'file':f'{root}/{A[k][0]}','arguments':A[k][1]+[f'-I{root}','-c',f'{root}/{A[k][0]}','-o',f'{k}.o']} for k in which]
def cwd_c(root): return root+'/own/c.c'
def value(root):
    a=subprocess.run(['g++-13','-std=gnu++23','-I.','-c','own/m.cpp','-o','m.o'],cwd=root,capture_output=True,text=True)
    b=subprocess.run(['gcc-13','-I.','-c','own/c.c' if os.path.exists(cwd_c(root)) else 'other/c.c','-o','c.o'],cwd=root,capture_output=True,text=True)
    c=subprocess.run(['g++-13','m.o','c.o','-o','x'],cwd=root,capture_output=True,text=True)
    return subprocess.run([root+'/x']).returncode if a.returncode==b.returncode==c.returncode==0 else 'ERR'+(a.stderr+b.stderr+c.stderr)[:200]
MAC=dict(BASE); MAC['own/shared.h']=SHARED.replace('int shared_c(int);','int shared_c(int);\n#define CALL(x) legacy::f(x)\n#define TXT(x) #x'); MAC['own/m.cpp']=BASE['own/m.cpp'].replace('return f(S{4})','return CALL(S{4})')
MAC['own/c.c']='#include "shared.h"\nint shared_c(int class) { return class; }\n'
MS=dict(MAC); MS['own/c.c']='#include "shared.h"\n#define T2(x) TXT(x)\nint shared_c(int class) { return class + (int)sizeof(T2(CALL(1))); }\n'
OUT={**BASE,'other/x.f90':BASE['own/x.f90']}
for prog,files0 in(('mac',MAC),('macstr',MS)):
  for which in((('cpp',),('cpp','c'),('cpp','f'),('cpp','c','f')) if prog=='zz' else (('cpp','c'),)):
    files=dict(files0)
    if 'f' not in which or prog!='plain': files.pop('own/x.f90')
    if prog=='skip' and 'f' in which: files['other/x.f90']=BASE['own/x.f90']
    files.setdefault('own/c.c',BASE['own/c.c'])
    if 'c' not in which: files['other/c.c']=files.pop('own/c.c').replace('"shared.h"','"own/shared.h"')
    for bn,(exe,fl) in B.items():
        d=f'{W}/{prog}-{"".join(k[0] if k!="cpp" else "x" for k in which)}-{bn}'
        if os.path.exists(d): shutil.rmtree(d)
        for f,t in files.items():
            os.makedirs(os.path.dirname(f'{d}/src/{f}'),exist_ok=True); open(f'{d}/src/{f}','w').write(t)
        r=d+'/src'; json.dump(entries(r,which),open(d+'/cdb.json','w'))
        v0=value(r)
        cmd=[exe,'migrate','run','--db',d+'/cdb.json','--from','legacy','--to','acme','--owned',r+'/own','--readonly',r+'/dep','--store',d+'/st','-j','2','--patch',d+'/p','--summary',d+'/q','--relative-to',r,'--judged-control','--judge-rounds','40',*fl]
        o=subprocess.run(cmd,capture_output=True,text=True,env=dict(os.environ,SLIP_HARNESS='1'))
        open(d+'/out.txt','w').write(' '.join(cmd)+'\n'+o.stdout+'\n---- stderr\n'+o.stderr)
        p=open(d+'/p').read() if os.path.exists(d+'/p') else ''
        q=json.load(open(d+'/q')) if os.path.exists(d+'/q') else {}
        v1='-'
        if p:
            shutil.copytree(r,d+'/post'); a=subprocess.run(['patch','-p0','-s'],input=p,cwd=d+'/post',capture_output=True,text=True); v1=value(d+'/post') if a.returncode==0 else 'PATCH '+a.stdout[:150]
        print(prog,'+'.join(which),bn,'exit',o.returncode,'stop',q.get('stop_reason'),'world',q.get('world'),'patch',len(p),'value',v0,'->',v1)
        for l in (o.stdout+o.stderr).splitlines():
            if any(w in l.lower() for w in('world','exclu','unsupported','left out','not selected','error','gap','/own/x.f90','/own/c.c')): print('     |',l[:260].replace(d,'D'))
