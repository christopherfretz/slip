# the unit outside the run, outside the owned tree: nothing says so. And which compilers mangle a constraint.
import os; src=open(os.path.dirname(os.path.abspath(__file__))+'/c.py').read(); exec(src[:src.index("J=[(n,m)")])
def cut(m,indb):
  d=f'{R}/cut-{m}-{indb}'; shutil.rmtree(d,ignore_errors=True); s=d+'/own'; e=d+'/ext'; os.makedirs(s); os.makedirs(e)
  F=P['class'][1]; open(s+'/m.cpp','w').write(F['m.cpp']); open(s+'/own.h','w').write(F['own.h']); open(e+'/b.cpp','w').write(F['b.cpp'].replace('dep/','')); open(e+'/dep.h','w').write(F['dep/dep.h'])
  c=[(s,'m.cpp')]+([(e,'b.cpp')] if indb else [])
  json.dump([dict(directory=x,file=f'{x}/{f}',arguments=['g++-13','-std='+STD,'-I'+x,'-c',f'{x}/{f}']) for x,f in c],open(d+'/cdb.json','w'))
  r=sp.run([SLIP,'migrate','run','--closed-world','--from','legacy','--to','acme','-j','2','--db',d+'/cdb.json','--owned',s,'--readonly',e,'--store',d+'/st','--summary',d+'/q','--relative-to',s,'--patch',d+'/p',*MODE[m]],cwd=d,env=env,capture_output=True,text=True)
  try:q=json.load(open(d+'/q'))
  except Exception: return f'cut {m} in-database={indb} NO SUMMARY '+r.stderr[-300:]
  shutil.copytree(s,d+'/i'); 
  if os.path.exists(d+'/p'): sp.run(['patch','-p0','-s','-i',d+'/p'],cwd=d+'/i')
  def v(o,cc):
    x=d+'/a'; y=sp.run([cc,'-std='+STD,o+'/m.cpp',e+'/b.cpp','-o',x],capture_output=True,text=True); return sp.run([x]).returncode if not y.returncode else 'ERR'
  k=q['stayer_census']; return f"cut {m} in-database={indb} moved {k['movers']}/{k['movers']+k['stayers']} {q['stop_reason']} g++13 {v(s,'g++-13'),v(d+'/i','g++-13')} clang19 {v(s,'clang++-19'),v(d+'/i','clang++-19')} closed_world {q.get('closed_world')} stderr {r.stderr[:200]!r}"
for m in MODE:
  for i in (True,False): print(cut(m,i))
q=json.load(open(f'{R}/cut-eng-False/q')); print('summary keys',sorted(q))
