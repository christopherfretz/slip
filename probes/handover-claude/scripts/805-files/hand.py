#!/usr/bin/env python3
"""hand.py <slip> <std> <rule text, ; between lines> <pre dir> <post dir>: verify's rows for an image made by hand (dep/ is read-only)."""
import sys,os,json,shutil,subprocess as sp,tempfile,glob
b,std,rule,pre,post=sys.argv[1:]; w=tempfile.mkdtemp(dir='$BUILD/hdr-scratch/dir/h'); env=dict(os.environ,SLIP_HARNESS='1')
shutil.copytree(pre,w+'/pre'); shutil.copytree(post,w+'/post')
us=[os.path.relpath(f,w+'/pre') for f in glob.glob(w+'/pre/**/*.cpp',recursive=True)]
json.dump([dict(directory=w+'/pre',file=u,arguments=[os.environ.get('CC1','g++-13'),'-std='+std,'-I'+w+'/pre','-c',u]) for u in us],open(w+'/cdb.json','w'))
open(w+'/rule.txt','w').write(rule.replace(';','\n')+'\n')
def s(*a):
  r=sp.run([b,*a],cwd=w,capture_output=True,text=True,env=env); return r
ro=['--readonly',w+'/pre/dep'] if os.path.isdir(w+'/pre/dep') else []
r=s('parse','--db','cdb.json','--store','store','-j','1','--owned',w+'/pre',*ro); plan=[l.split()[-1] for l in r.stdout.splitlines() if l.startswith('plan')][0]
im=['--root',w+'/pre','--post',w+'/post']; ro=['--readonly',w+'/pre/dep'] if os.path.isdir(w+'/pre/dep') else []
r=s('declare','--plan',plan,'--store','store','--from','rule.txt','--out','d.decl','--owned',w+'/pre',*ro,*im)
if r.returncode: print('DECLARE',r.stderr[:400]); sys.exit(1)
r=s('verify','--plan',plan,'--store','store','--round','1','--declared','d.decl',*im,'--findings','1000','--locate','1000','--report','rep.json')
q=json.load(open(w+'/rep.json')); print(std,'verdict',q.get('verdict'),'rc',r.returncode)
def walk(o):
  if isinstance(o,dict):
    if 'kind' in o and ('name' in o or 'names' in o) and o['kind'] in('changed','added','removed','indeterminate','derived_changed','derived_indeterminate','derived_added','derived_removed'): print('   ',o['kind'],str(o.get('name') or o.get('names'))[:120])
    for v in o.values(): walk(v)
  elif isinstance(o,list):
    for v in o: walk(v)
walk(q)
import re
t=json.dumps(q)+r.stdout+r.stderr; m=re.findall(r'recorded_part_differs\W+(\d+)',t); print('    recorded part differs:',m or 'not counted (0)')
