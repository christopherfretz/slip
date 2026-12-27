import sys; sys.path.insert(0,'$BUILD/617-scratch'); import json,shutil,pathlib,ord2 as o
R='$BUILD/617-scratch/na/run/wr-call-cache_deduced_body-20/'
main=open(R+'s/m.cpp').read(); dep=open(R+'dep/d.h').read()
for std in('c++20','c++23'):
  for m in('ord','lad'):
      w=pathlib.Path(f'$BUILD/617-scratch/wr/{std}.{m}'); shutil.rmtree(w,ignore_errors=True); (w/'s/dep').mkdir(parents=True); (w/'s/dep/d.h').write_text(dep); (w/'s/m.cpp').write_text(main.replace('"d.h"','"dep/d.h"'))
      (w/'cdb.json').write_text(json.dumps([{'directory':str(w/'s'),'file':'m.cpp','arguments':['clang++','-std='+std,'-c','m.cpp']}]))
      q=o.sh(['$BUILD/617-scratch/slip-u5','migrate','run','--db','cdb.json','--from','legacy','--to','acme','--owned','s','--readonly','s/dep','--store','st','-j','1','--patch','p','--summary','j','--relative-to','s',*(['--site-ladders','--judge-rounds','20'] if m=='lad' else [])],w)
      j=json.loads((w/'j').read_text())
      print(std,m,'PUB' if (w/'p').exists() and (w/'p').read_text().strip() else '-',j.get('stop_reason'),j['stayer_census']['pinned_by_class'],[(r['stop_reason'],[(y.get('findings'),y.get('causes')) for y in (r.get('publication') or {}).get('rejected',[])]) for r in j.get('rounds',[])],q.stderr[-200:] if q.returncode else '')
