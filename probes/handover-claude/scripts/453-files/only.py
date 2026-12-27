# the whole database is given, --only selects one unit (or a command of the database cannot be read): what does the run say?
import os; src=open(os.path.dirname(os.path.abspath(__file__))+'/c.py').read(); exec(src[:src.index("J=[(n,m)")])
def one(m,how):
  d=f'{R}/only-{m}-{how}'; shutil.rmtree(d,ignore_errors=True); s=d+'/own'; e=d+'/ext'; os.makedirs(s); os.makedirs(e)
  F=P['class'][1]; open(s+'/m.cpp','w').write(F['m.cpp']); open(s+'/own.h','w').write(F['own.h']); open(e+'/b.cpp','w').write(F['b.cpp'].replace('dep/','')); open(e+'/dep.h','w').write(F['dep/dep.h'])
  bad=['-fno-such-flag-at-all'] if how=='badflag' else []
  c=[(s,'m.cpp',[]),(e,'b.cpp',bad)]
  json.dump([dict(directory=x,file=f'{x}/{f}',arguments=['g++-13','-std='+STD,*b,'-I'+x,'-c',f'{x}/{f}']) for x,f,b in c],open(d+'/cdb.json','w'))
  r=sp.run([SLIP,'migrate','run','--closed-world','--from','legacy','--to','acme','-j','2','--db',d+'/cdb.json','--owned',s,'--readonly',e,'--store',d+'/st','--summary',d+'/q','--relative-to',s,'--patch',d+'/p',*(['--only','m.cpp'] if how=='only' else []),*MODE[m]],cwd=d,env=env,capture_output=True,text=True)
  try:q=json.load(open(d+'/q'))
  except Exception: return f'{m} {how} NO SUMMARY exit {r.returncode} '+r.stderr[-400:]
  shutil.copytree(s,d+'/i')
  if os.path.exists(d+'/p'): sp.run(['patch','-p0','-s','-i',d+'/p'],cwd=d+'/i')
  def v(o,cc):
    x=d+'/a'; y=sp.run([cc,'-std='+STD,o+'/m.cpp',e+'/b.cpp','-o',x],capture_output=True,text=True); return sp.run([x]).returncode if not y.returncode else 'ERR'
  k=q['stayer_census']; return f"{m} {how} moved {k['movers']}/{k['movers']+k['stayers']} {q['stop_reason']} g++13 {v(s,'g++-13'),v(d+'/i','g++-13')} closed_world {q.get('closed_world')} frozen {q.get('frozen_observers')} exit {r.returncode} stdout {r.stdout[-300:]!r} stderr {r.stderr[:300]!r}"
for m in MODE:
  for h in ('only','badflag'): print(one(m,h),flush=True)
q=json.load(open(f'{R}/only-eng-only/q')); print({k:v for k,v in q.items() if any(t in k for t in ('observ','select','exclud','world','plan'))})
