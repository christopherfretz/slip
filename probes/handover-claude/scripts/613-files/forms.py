import re,subprocess,sys
t=open('$BUILD/wt/613/crates/slip_cli/tests/verify_wrong_images/block_scope_nominees.rs').read()
def lst(n):
    b=t.split('const '+n+': ')[1].split('= &[' if n!='KINDS' else '= [',1)[1].split('\n];')[0]
    return [tuple(s.replace('\\"','"') for s in re.findall(r'"((?:[^"\\]|\\.)*)"',l)) for l in b.split('\n') if l.strip().startswith('("')]
F17,F23,K=lst('CXX17'),lst('CXX23'),lst('KINDS')
TASK=t.split('const TASK: &str = "')[1].split('";')[0]
DEP='#pragma once\nnamespace mason { struct Dep { int v; }; constexpr int d() { return 0; } }\n'
def prog(forms,std,kind,at,named,main=False):
    s='#include "dep.h"\n#define V 7\nnamespace %s { constexpr int f() { return V; } }\nnamespace other { constexpr int f() { return 50; } }\n'%at
    if std=='c++23': s+=TASK
    body=dict(K)[kind].replace('@',named)
    co='{ '+body.replace('return','co_return')+' }'
    for n,f,c in forms: s+=f.replace('$','g_'+n).replace('!','{ '+body+' }').replace('@',co)+'\n'
    return s
if __name__=='__main__':
    open('$BUILD/613-scratch/forms/dep.h','w').write(DEP)
    for std in ('c++17','c++23'):
        fs=F17+(F23 if std=='c++23' else [])
        for k,_ in K:
            if len(sys.argv)>1 and k not in sys.argv[1:]: continue
            for at,nm in (('llvm','llvm'),('mason','mason'),('mason','other')):
                s=prog(fs,std,k,at,nm)
                s+='#include <cstdio>\nint main() {\n'+''.join('{ int x = %s; if (x != 7) printf("%s=%%d ", x); }\n'%(c.replace('$','g_'+n),n) for n,_,c in fs)+'}\n'
                if std=='c++23': s=s.replace('namespace std {\ntemplate<class P','#include <cstdio>\nnamespace std {\ntemplate<class P',1)
                open('$BUILD/613-scratch/forms/a.cpp','w').write(s)
                r=subprocess.run(['clang++-19','-w','-std='+std,'-I$BUILD/613-scratch/forms','$BUILD/613-scratch/forms/a.cpp','-o','$BUILD/613-scratch/forms/a'],capture_output=True,text=True)
                print(std,k,nm,'\n'.join([l for l in r.stderr.split('\n') if 'error' in l][:4]) if r.returncode else subprocess.run(['$BUILD/613-scratch/forms/a'],capture_output=True,text=True).stdout)
