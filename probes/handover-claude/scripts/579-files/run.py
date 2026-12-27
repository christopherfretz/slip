#!/usr/bin/env python3
# run.py <binary> <mode> <progdir> [-v]
import sys,os,json,subprocess,re,shutil
binp,mode,prog=sys.argv[1:4]; v='-v' in sys.argv
opts={'ord':[], 'ordj':['--judge-rounds','20'],'lad':['--site-ladders','--judge-rounds','20']}[mode]
tag=os.path.basename(prog.rstrip('/'))+'-'+mode+'-'+os.path.basename(binp)
root=os.path.dirname(os.path.abspath(__file__))+'/roots/'+tag
if os.path.isdir(root): shutil.rmtree(root)
src=root+'/src'; os.makedirs(src+'/dep')
units=[];policy='';orig={}
for n in sorted(os.listdir(prog)):
    t=open(prog+'/'+n).read()
    if n=='policy': policy=t; continue
    p=n.replace('@','/'); open(src+'/'+p,'w').write(t); orig[p]=t
    if n.endswith('.cpp'): units.append(n)
cc=shutil.which('clang++-19')
json.dump([{'directory':src,'file':src+'/'+u,'arguments':[cc,'-std=c++20','-I'+src,'-c',src+'/'+u]} for u in units],open(src+'/compile_commands.json','w'))
open(root+'/policy','w').write(policy)
for u in units:
    r=subprocess.run([cc,'-std=c++20','-I'+src,'-fsyntax-only',src+'/'+u],capture_output=True,text=True)
    if r.returncode: print('PRE DOES NOT COMPILE',r.stderr[:600]); sys.exit()
a=[binp,'migrate','run','--from','legacy','--to','acme','-j','1']+opts+['--policy',root+'/policy','--db',src+'/compile_commands.json','--owned',src,'--readonly',src+'/dep','--store',root+'/store','--summary',root+'/summary.json','--relative-to',src,'--patch',root+'/final.patch','--vfs',root+'/vfs.json']
r=subprocess.run(a,env=dict(os.environ,SLIP_HARNESS='1'),capture_output=True,text=True)
print('####',tag,'exit',r.returncode)
if r.returncode: print(r.stderr[-1500:]); sys.exit()
s=json.load(open(root+'/summary.json'))
print('stop',s.get('stop_reason'),'state',s.get('plan_state'),'pins',s.get('pins_added'))
l=s.get('site_ladders') or {}
if not isinstance(l,dict): l=next((r['site_ladders'] for r in s['rounds'] if isinstance(r.get('site_ladders'),dict)),{})
B=root+'/store/blobs'
def digests(b):
    return [f for f in os.listdir(B) if bytes.fromhex(f) in b] if os.path.isdir(B) else []
def show(oid,label):
    for d,_,fs in os.walk(root+'/store'):
        for f in fs:
            if f.startswith(oid): 
                b=open(d+'/'+f,'rb').read()
                for h in digests(b):
                    t=open(B+'/'+h).read()
                    if t not in orig.values(): print('  ',label,'|',t.replace('\n','\n        '))
seen=set()
def walk(x):
    if isinstance(x,dict):
        for k,y in x.items():
            if k=='overlay' and isinstance(y,str) and y not in seen: seen.add(y); show(y,'image %d'%len(seen))
            else: walk(y)
    elif isinstance(x,list):
        for y in x: walk(y)
walk(l); walk(s['rounds'])
p=open(root+'/final.patch').read() if os.path.exists(root+'/final.patch') else ''
print('PATCH\n'+'\n'.join(q for q in p.split('\n') if q[:1] in '+-' and q[:3] not in('+++','---')))
for i,b in enumerate(l.get('blame') or []):
    for x in b.get('refutations') or []:
        t=x.get('target') or {}; ev=x.get('evidence') or {}
        if isinstance(t,str): t={'path':t}
        print(' J%d'%i,str(x.get('reader'))[:4],x['reason'],x.get('blame'),(t.get('path')or'').split('/')[-1][:20],t.get('lo'),str(ev.get('message') or '')[:150])
if v or l:
  for x in l.get('sites') or []:
    if x.get('slot') is None: print('  site',x['path'].split('/')[-1],x['lo'],x['hi'],repr(open(x['path']).read()[x['lo']:x['hi']]),x['classes'],'cand',x['candidates'],'rung',x['rung'],x['comparison'])
g=lambda k:[r.get(k) for r in s['rounds']]
print('refusals',g('requalify_refusals'),'rounds',len(s['rounds']))
if os.path.exists(root+'/vfs.json'):
  for u in units:
    r=subprocess.run([cc,'-std=c++20','-I'+src,'-ivfsoverlay',root+'/vfs.json','-fsyntax-only',src+'/'+u],capture_output=True,text=True)
    print('post',u,'OK' if r.returncode==0 else 'FAILS '+r.stderr[:300])
if len(units)>1 and os.path.exists(root+'/vfs.json') and any('main()' in t for t in orig.values()):
    r=subprocess.run([cc,'-std=c++20','-I'+src,'-ivfsoverlay',root+'/vfs.json']+[src+'/'+u for u in units]+['-o',root+'/prog'],capture_output=True,text=True)
    print('LINK','OK' if r.returncode==0 else 'FAILS '+r.stderr[:400])
if v: print({k:(w if not isinstance(w,(list,dict)) else '...') for k,w in s.items()})
