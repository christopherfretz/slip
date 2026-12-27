import os,sys,json,subprocess,shutil
S=os.path.dirname(os.path.abspath(__file__)); cc=shutil.which('clang++-19')
H="#pragma once\nnamespace llvm { namespace sys { int f(); } }\n"
D='#include "a.h"\nnamespace llvm { namespace sys { int f() { return 7; } } }\n'
P={
 'global':  {'a.h':H,'d.cpp':D,'m.cpp':'#include "a.h"\nusing namespace llvm;\nusing namespace sys;\nint g() { return f(); }\nint main() { return g(); }\n'},
 'qualified':{'a.h':H,'d.cpp':D,'m.cpp':'#include "a.h"\nusing namespace llvm::sys;\nint g() { return f(); }\nint main() { return g(); }\n'},
 'inside':  {'a.h':H,'d.cpp':D,'m.cpp':'#include "a.h"\nnamespace llvm { using namespace sys; int g() { return f(); } }\nint main() { return llvm::g(); }\n'},
 'qualuse': {'a.h':H,'d.cpp':D,'m.cpp':'#include "a.h"\nusing namespace llvm;\nusing namespace sys;\nint g() { return sys::f(); }\nint main() { return g(); }\n'},
 'withext': {'a.h':H,'d.cpp':D,'m.cpp':'#include "a.h"\nnamespace llvm { int h() { return 0; } }\nusing namespace llvm;\nusing namespace sys;\nint g() { return f() + h(); }\nint main() { return g(); }\n'},
}
for b,binp in [x.split('=') for x in sys.argv[1:]]:
  for frm,to in [('llvm::sys','llvm::msys'),('llvm','mason')]:
    for n,fs in P.items():
      for mode,o in [('ord',[]),('lad',['--site-ladders','--judge-rounds','20'])]+([('judged',['--judged-control','--judge-rounds','20'])] if b=='584' else []):
        r=f'{S}/w/{b}-{n}-{mode}-{to.replace("::","_")}'
        if os.path.isdir(r): shutil.rmtree(r)
        src=r+'/src'; os.makedirs(src)
        for f,t in fs.items(): open(f'{src}/{f}','w').write(t)
        us=['d.cpp','m.cpp']
        json.dump([{'directory':src,'file':f'{src}/{u}','arguments':[cc,'-std=c++20','-I'+src,'-c',f'{src}/{u}']} for u in us],open(src+'/cdb.json','w'))
        p=subprocess.run([binp,'migrate','run','--from',frm,'--to',to,'-j','1']+o+['--db',src+'/cdb.json','--owned',src,'--store',r+'/store','--summary',r+'/s.json','--relative-to',src,'--patch',r+'/p','--vfs',r+'/v.json'],env=dict(os.environ,SLIP_HARNESS='1'),capture_output=True,text=True)
        res='';pt=''
        if os.path.exists(r+'/v.json'):
          c=subprocess.run([cc,'-std=c++20','-I'+src,'-ivfsoverlay',r+'/v.json']+[f'{src}/{u}' for u in us]+['-o',r+'/x'],capture_output=True,text=True)
          res='run '+str(subprocess.run([r+'/x']).returncode) if c.returncode==0 else 'NO BUILD '+c.stderr[:200]
          pt=' / '.join(l for l in open(r+'/p').read().split('\n') if l[:1]=='+' and l[:3]!='+++')
        st=json.load(open(r+'/s.json')).get('stop_reason') if os.path.exists(r+'/s.json') else None
        print(b,to,n,mode,'exit',p.returncode,st,res); 
        if p.returncode or 'NO BUILD' in res: print('    ',p.stderr.strip()[-700:].replace('\n','\n     '))
        else: print('    ',pt[:330])
