# the other direction: detail and kas are read-only, has moves and has to name legacy::md::detail
import sys,os,re,json,shutil,subprocess
sys.argv=[sys.argv[0]]+sys.argv[1:]
src=open('$BUILD/764-scratch/forms.py').read().split("if __name__=='__main__'")[0]; exec(src)
STD='20'
for n,(t,c) in {**F,**F20}.items():
  if 'S@' in t or 'lambda' in n or n in('inline variable template',) or not re.search(RX,n): continue
  g=lambda nm,b: t.replace('BODY',b).replace('@',nm)
  cl=lambda nm,v: 'legacy::md::'+c.replace('@',nm).replace('#',str(v))
  o='#pragma once\n#include "%s"\nnamespace legacy { namespace md {\n%s\n} }\n'
  files={'dep/i.h':I%'\n'.join(v for k,v in H.items() if re.search(r'detail::%s\b'%k,t)),
   'dep/k.h':o%('i.h',g('kas','static int n = 0; return n += m;'))+'int other();\n',
   'has.h':o%('dep/i.h',g('has','return 1 + m;')),
   'b.cpp':'#include "dep/k.h"\nint other() { return '+cl('kas',5)+'; }\n',
   'm.cpp':'#include "has.h"\n#include "dep/k.h"\nint main() { other(); return '+cl('has',3)+' + '+cl('kas',2)+' + legacy::md::apart(); }\n'}
  for m in MD:
    r=f"{W}/{re.sub(r'[^a-z0-9]+','-',n)}-{m}"; shutil.rmtree(r,ignore_errors=True); s=r+'/src'; os.makedirs(s+'/dep')
    for f,x in files.items(): open(f'{s}/{f}','w').write(x)
    json.dump([{'directory':s,'file':f'{s}/{u}.cpp','arguments':['clang++-19','-std=c++'+STD,'-I'+s,'-c',f'{s}/{u}.cpp']} for u in 'bm'],open(r+'/db.json','w'))
    b=values(s,STD)
    p=call(SLIP,'migrate','run','--from','legacy','--to','acme','-j','1','--closed-world',*M[m],'--db',r+'/db.json','--owned',s,'--readonly',s+'/dep','--store',r+'/st','--summary',r+'/q','--relative-to',s,'--patch',r+'/p',env=ENV)
    q=json.load(open(r+'/q')) if os.path.exists(r+'/q') else {}
    st=q.get('stop_reason','EXIT %d %s'%(p.returncode,p.stderr[-200:].replace('\n',' ')))
    if not(os.path.exists(r+'/p') and os.path.getsize(r+'/p')): print(f'{n:34} {m:8} {st} nothing published {b}',flush=True); continue
    shutil.copytree(s,r+'/pre'); assert call('patch','-s','-p0','-i',r+'/p',cwd=s).returncode==0
    a=values(s,STD); h=open(s+'/has.h').read(); y=[l for l in h.splitlines() if 'template' in l][0]
    print(f"{n:34} {m:8} {st} {'WRONG' if a!=b else 'same '} {b} -> {a} | {'has MOVES' if 'namespace acme' in h else 'has stays'} {y[:130]}",flush=True)
