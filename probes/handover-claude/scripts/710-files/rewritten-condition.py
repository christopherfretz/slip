import os,subprocess,json,shutil,sys
B=sys.argv[1]; tag=sys.argv[2]; W=f'$BUILD/710-scratch/cond/w-{tag}'
# name: (cond before, cond after)
C={'plain':('#if 0','#if 1'),'plain-ifdef':('#ifdef OWN_NONE','#ifndef OWN_NONE'),'indent':('#if 0',' #if 1'),'digraph':('#if 0','%:if 1'),'indent-ifdef':('#ifdef OWN_NONE','  #ifndef OWN_NONE'),'space-after':('#if 0','# if 1'),'comment-before':('#if 0','/**/#if 1'),'indent-stay':('#if 2',' #if 1')}

shutil.rmtree(W,ignore_errors=True)
def w(p,t): os.makedirs(os.path.dirname(p),exist_ok=True); open(p,'w').write(t)
def run(a,cwd): return subprocess.run(a,cwd=cwd,capture_output=True,text=True,env={**os.environ,'SLIP_HARNESS':'1'})
for std in ('c++17','c++20','c++23'):
  for world in ([],['--open-world']):
    for place in ('own','main'):
      for n,(a,b) in C.items():
        r=f'{W}/{std}{len(world)}{place}{n}'; v=[]
        for side,cond,ns in (('s',a,'old'),('post',b,'fresh')):
            g=f'#line 7\n{cond}\n#line 90\n#endif\ninline int l(int v = __builtin_LINE()) {{ return v; }}\ninline int z() {{ return l(); }}\n'
            h=f'#pragma once\nnamespace {ns} {{ struct T; }}\n'
            w(f'{r}/{side}/own/h.h',h+(g if place=='own' else ''))
            w(f'{r}/{side}/m.cpp','#include "own/h.h"\n'+(g if place=='main' else '')+'int main() { return z(); }\n')
            x=run(['clang++-19','-std='+std,'-I.','m.cpp','-o','../'+side+'.x'],f'{r}/{side}'); assert not x.returncode,x.stderr
            v.append(run([f'{r}/{side}.x'],r).returncode)
        s=r+'/s'; w(r+'/cdb.json',json.dumps([{'directory':s,'file':'m.cpp','command':f'clang++ -std={std} -I. -c m.cpp'}])); w(r+'/t.txt','relocate old => :: fresh\n')
        o=run([B,'parse','--db','cdb.json','--store','store','-j','2']+world,r); plan=[l.split()[1] for l in o.stdout.splitlines() if l.startswith('plan ')][0]
        im=['--root',s,'--post',r+'/post']
        d=run([B,'declare','--plan',plan,'--store','store','--from','t.txt','--out','d.decl']+im+['--owned','s'],r); assert not d.returncode,d.stdout+d.stderr
        q=run([B,'verify','--plan',plan,'--store','store']+im+['--declared','d.decl'],r)
        print(std,'open' if world else 'closed',place,n,v,'exit',q.returncode,[l for l in q.stdout.splitlines() if l.startswith(('verdict','cause'))],q.stderr[:150],flush=True)
