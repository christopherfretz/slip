import json,os,pathlib,shutil,subprocess,sys
W=pathlib.Path('$BUILD/617-scratch/own/run'); ENV={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO','SLIP_JOBSERVER_FIFO')}; ENV['SLIP_HARNESS']='1'
sh=lambda c,w: subprocess.run(['nice','-n','10','timeout','300',*map(str,c)],cwd=w,capture_output=True,text=True,env=ENV)
A='namespace legacy { inline int f() { return 7; } }\nint g();\nint main() { return legacy::f() + g(); }\n'
DEP='#ifndef OWN\n#include "missing.h"\n#endif\n'
C={'edited-reader':({'m.cpp':'#define OWN 1\n#include "d.h"\n'+A+'int g() { return 0; }\n'},[]),
'unedited-reader-define':({'m.cpp':A,'b.cpp':'#define OWN 1\n#include "d.h"\nint g() { return 0; }\n'},[]),
'unedited-reader-flag':({'m.cpp':A,'b.cpp':'#include "d.h"\nint g() { return 0; }\n'},['-DOWN']),
'edited-reader-flag':({'m.cpp':'#include "d.h"\n'+A+'int g() { return 0; }\n'},['-DOWN']),
'unedited-reads-edited-nothing':({'m.cpp':A,'b.cpp':'#define OWN 1\n#include "d.h"\nnamespace legacy { int z; }\nint g() { return 0; }\n'},[])}
for slip in sys.argv[1:]:
  for n,(fs,fl) in C.items():
    for std in('c++17','c++23'):
      for m,x in(('ord',[]),('lad',['--site-ladders'])):
        w=W/f'{n}-{m}'; shutil.rmtree(w,ignore_errors=True); (w/'s').mkdir(parents=True); (w/'ro').mkdir(); (w/'ro/d.h').write_text(DEP); [(w/'s'/f).write_text(t) for f,t in fs.items()]
        (w/'cdb.json').write_text(json.dumps([{'directory':str(w/'s'),'file':f,'arguments':['clang++','-std='+std,*fl,'-I'+str(w/'ro'),'-c',f]} for f in fs]))
        q=sh([slip,'migrate','run','--closed-world','--db','cdb.json','--from','legacy','--to','acme','--owned','s','--readonly','ro','--store','st','-j','1','--patch','p','--summary','j','--relative-to','s',*x],w)
        t=(w/'j').read_text() if (w/'j').exists() else '{}'; j=json.loads(t); p=(w/'p').read_text() if (w/'p').exists() else ''; pub=j.get('publication') or {}
        print(n,std,m,'PATCH '+' '.join(l[4:].split('\t')[0].split('/')[-1] for l in p.splitlines() if l.startswith('+++')) if p.strip() else 'nothing',j.get('stop_reason'),[(k,[(y['main'].split('/')[-1],y.get('findings'),y.get('causes')) for y in pub.get(k,[])]) for k in('rejected','published_not_verified') if pub.get(k)],'pending',[(str(r)[:0],r.get('causes') or r.get('cause')) for r in (j.get('carried_pending') or [])] or (json.dumps(j)[json.dumps(j).find('skipped-'):][:60] if 'skipped-' in t else ''),q.stderr[-150:] if not p and not j else '',flush=True)
