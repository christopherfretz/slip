import os,sys,json,pathlib,shutil,subprocess
os.environ.setdefault('BINS','e641=$BUILD/641-scratch/slip-e641'); name,body,pre=sys.argv[1:4]; std=sys.argv[4] if len(sys.argv)>4 else 'c++20'
sys.argv=['h.py']; os.environ['CAST']='1'
import h; q5=h.q5; q5.sh=h._sh
r=pathlib.Path('$BUILD/641-scratch/q/one')/name; shutil.rmtree(r,ignore_errors=True); src=r/'src'; src.mkdir(parents=True)
P=q5.P[name] if name in q5.P else q5.v(body,pre=pre,mask='false')
(src/'os.h').write_text(P[0]); (src/'m.cpp').write_text(P[1]); (r/'bm.h').write_text(P[2])
(r/'cdb.json').write_text(json.dumps([{'directory':str(src),'file':str(src/'m.cpp'),'arguments':[q5.CC,'-std='+std,'-c',str(src/'m.cpp')]}]))
for b in os.environ['BINS'].split(','):
  b,slip=b.split('='); d=r/b; d.mkdir()
  q=q5.sh([slip,'migrate','run','--from','llvm::sys','--to','llvm::msys','-j','1','--judged-control','--judge-rounds','40','--db',r/'cdb.json','--owned',src,'--readonly',r/'bm.h','--store',d/'st','--patch',d/'p','--summary',d/'s.json','--declared',d/'d','--relative-to',src,'--vfs',d/'v.json'])
  s=json.loads((d/'s.json').read_text()); print(name,b,s['stop_reason'],'patch',len((d/'p').read_text())); print({k:v for k,v in s.items() if k in('publication','frozen_observers','judged','refutations','not_accepted')} if len(sys.argv)>=1 else ''); print(q.stdout[-1500:],q.stderr[-800:])
