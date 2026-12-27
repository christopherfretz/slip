# the engine on the nine dependent shapes, with the header's text in the main file
import json,pathlib,shutil,subprocess,sys
sys.argv=['h.py']; sys.path.insert(0,'$BUILD/641-scratch/q'); import h; q5=h.q5
for k in 'generic_dep generic_var nested_generic_dep twice_dep twice_dep2 class_tmpl class_tmpl_nsdmi class_tmpl_defarg var_tmpl_lambda'.split():
  for t in('fail','sel','dest'):
    P=q5.P.get(t+'_'+k)
    if not P: print(t,k,'none'); continue
    r=pathlib.Path('$BUILD/641-scratch/q/mainfile')/(t+'_'+k); shutil.rmtree(r,ignore_errors=True); src=r/'src'; src.mkdir(parents=True)
    (r/'bm.h').write_text(P[2]); (src/'m.cpp').write_text(P[0].replace('#pragma once\n','')+P[1].replace('#include "os.h"\n',''))
    (r/'c.json').write_text(json.dumps([{'directory':str(src),'file':str(src/'m.cpp'),'arguments':[q5.CC,'-std=c++20','-c',str(src/'m.cpp')]}]))
    q=subprocess.run(['$BUILD/641-scratch/slip-e641','migrate','run','--from','llvm::sys','--to','llvm::msys','-j','1','--judged-control','--judge-rounds','40','--db',r/'c.json','--owned',src,'--readonly',r/'bm.h','--store',r/'st','--patch',r/'p','--summary',r/'s.json','--declared',r/'d','--relative-to',src,'--vfs',r/'v.json'],capture_output=True)
    if not (r/'s.json').exists(): print(t,k,'NO SUMMARY',q.stderr[-300:]); continue
    s=json.loads((r/'s.json').read_text()); print(t,k,s['stop_reason'],'patch',len((r/'p').read_text()) if (r/'p').exists() else 0,flush=True)
