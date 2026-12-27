import json,subprocess,os,shutil,sys
S='$BUILD/628-scratch/slip-v1'; env=dict(os.environ,SLIP_HARNESS='1')
for case,base in [('indet_elab','p6'),('indet_other','p6'),('indet_hdr','p6'),('decltype','p6'),('u_trail','p5'),('u_nsdecltype','p5'),('u_alias','p5')]:
  for m in 'ol':
    d=f'$BUILD/628-scratch/{base}/{case}-c++23-{m}'; j=json.load(open(d+'/summary.json'))
    st=d+'/vstore'; shutil.rmtree(st,ignore_errors=True); src=d+'/src'
    r=subprocess.run([S,'parse','-j','1','--db',src+'/compile_commands.json','--store',st,'--owned',src,'--readonly',src+'/dep'],capture_output=True,text=True,env=env)
    plan=[l[5:].strip() for l in r.stdout.splitlines() if l.startswith('plan ')][0]
    shutil.copytree(d+'/store/blobs',st+'/blobs',dirs_exist_ok=True)
    for x in os.listdir(d+'/store'):
        if 'overlay' in x: shutil.copytree(d+'/store/'+x,st+'/'+x,dirs_exist_ok=True)
    r=subprocess.run([S,'verify','--round','1','--findings','1000','-j','1','--plan',plan,'--overlay',j['overlay'],'--store',st,'--declared',d+'/d.decl','--report',d+'/report.json'],capture_output=True,text=True,env=env)
    print('=====',case,m,'rc',r.returncode,r.stderr[:300])
    try: q=json.load(open(d+'/report.json'))
    except Exception as e: print(e); continue
    print({k:v for k,v in q['observers'].items() if v})
    if m=='o':
      print('\n'.join(l for l in r.stdout.splitlines() if l.startswith(('finding','  ','mismatch','cause','note','group','observer mism','changed','indet'))))
      print({k:q[k] for k in q if k in('verdict','observers','causes','strings')})
      for k in ('findings','groups','indeterminate','not_accepted','verified_by_outcome'):
        if k in q: print(k,json.dumps(q[k])[:1600])
      print(list(q))
