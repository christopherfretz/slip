import sys,os,re,json,subprocess
sys.argv=['h','rec0','x=x','eng','20']; exec(open('$BUILD/737-scratch/h.py').read().split("if __name__")[0])
S='$BUILD/737-scratch/rec/p'; 
for n in ('k-legacy-ptr-ck','k-legacy-ptr-call','k-acme-ptr-ck'):
  for after in (0,1):
    for cc in ('clang++-19','clang++-22'):
      d=f'{S}/{n}-{after}-{cc}'; shutil.rmtree(d,ignore_errors=True); os.makedirs(d+'/dep'); x=P[n]['m.cpp']
      if after: x=x.replace('legacy::Base::','acme::Base::').replace('namespace legacy','namespace acme').replace('legacy::OB','acme::OB').replace('legacy::B','acme::B') if 'acme' in n else x.replace('namespace legacy','namespace acme').replace('::legacy::','::acme::').replace(': legacy::OB',': acme::OB').replace('h.p->legacy','h.p->acme')
      open(d+'/m.cpp','w').write(x); frm,to=('acme','other') if after else ('legacy','acme')
      json.dump([{'directory':d,'file':d+'/m.cpp','arguments':[cc,'-std=c++20','-c',d+'/m.cpp']}],open(d+'/cdb.json','w'))
      subprocess.run(['$BUILD/737-scratch/slip-r','migrate','run','--closed-world','--from',frm,'--to',to,'-j','1','--db',d+'/cdb.json','--owned',d,'--readonly',d+'/dep','--store',d+'/st','--summary',d+'/q','--max-rounds','1','--patch',d+'/p'],capture_output=True,text=True,env=dict(env,T737LOG=d+'/log',T737REC='1'))
      print('==',n,'after' if after else 'before',cc,'value',val(cc,'c++20',d,d+'/x'),'g++-13',val('g++-13','c++20',d,d+'/x'))
      try: L=open(d+'/log').read().split('\n')
      except Exception as e: L=[str(e)]
      seen=[]
      for l in L:
        if l not in seen and ('::' in l): seen.append(l)
      for l in seen[:14]: print('  ',l[:260])
