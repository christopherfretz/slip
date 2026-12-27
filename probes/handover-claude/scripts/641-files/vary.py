# one plain template, no lambda: header or main file, outer or nested namespace
import json,pathlib,shutil,subprocess,sys
CC=sys.argv[1]; slip=sys.argv[2]
RO='#pragma once\ntemplate <bool B, class T = void> struct enable_if {};\ntemplate <class T> struct enable_if<true, T> { using type = T; };\nnamespace NS {\ntemplate <class E> struct is_mask { static constexpr bool value = false; };\ntemplate <class E, class = typename enable_if<is_mask<E>::value>::type> constexpr E operator|(E, E) { return static_cast<E>(50); }\n}\n'
B='namespace NS { enum Flags { RO = 2, WO = 5 }; template <class T> unsigned g(T a) { return int(a | T(5)); } inline unsigned f() { return g(RO); } }\n'
for ns,to in(('llvm::sys','llvm::msys'),('llvm','mason'),('sys','msys')):
  for where in('header','main'):
    r=pathlib.Path('$BUILD/641-scratch/q/vary')/(ns.replace('::','_')+'_'+where); shutil.rmtree(r,ignore_errors=True); src=r/'src'; src.mkdir(parents=True)
    f=lambda t:t.replace('NS',ns)
    (r/'bm.h').write_text(f(RO)); m='int main() { return '+ns+'::f(); }\n'
    if where=='header': (src/'os.h').write_text('#pragma once\n#include "../bm.h"\n'+f(B)); (src/'m.cpp').write_text('#include "os.h"\n'+m)
    else: (src/'m.cpp').write_text('#include "../bm.h"\n'+f(B)+m)
    (r/'c.json').write_text(json.dumps([{'directory':str(src),'file':str(src/'m.cpp'),'arguments':[CC,'-std=c++20','-c',str(src/'m.cpp')]}]))
    q=subprocess.run([slip,'migrate','run','--from',ns,'--to',to,'-j','1','--judged-control','--judge-rounds','40','--db',r/'c.json','--owned',src,'--readonly',r/'bm.h','--store',r/'st','--patch',r/'p','--summary',r/'s.json','--declared',r/'d','--relative-to',src,'--vfs',r/'v.json'],capture_output=True)
    if not (r/'s.json').exists(): print(ns,where,'NO SUMMARY',q.returncode,q.stderr.decode()[-600:]); continue
    s=json.loads((r/'s.json').read_text()); p=(r/'p').read_text() if (r/'p').exists() else ''
    print(ns,where,s['stop_reason'],'patch',len(p),flush=True)
