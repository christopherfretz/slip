#!/usr/bin/env python3
# tri.py <binary> <label> <ord|lad> <progdir>: one JSON line
import sys,os,json,subprocess,shutil,re
S,lab,mode,prog=sys.argv[1:5]; n=os.path.basename(prog.rstrip('/')); E={**os.environ,'SLIP_HARNESS':'1'}
d=os.path.dirname(os.path.abspath(__file__))+f'/roots/{n}-{mode}-{lab}'; shutil.rmtree(d,ignore_errors=True)
os.makedirs(d+'/src/dep'); units=[];pol='';pre={}
for f in sorted(os.listdir(prog)):
    t=open(prog+'/'+f).read()
    if f=='policy': pol=t; continue
    p=f.replace('@','/'); open(d+'/src/'+p,'w').write(t); pre[p]=t
    if f.endswith('.cpp'): units.append(p)
open(d+'/pol','w').write(pol); cc='clang++-19'
json.dump([{'directory':d+'/src','file':d+'/src/'+u,'arguments':['/usr/bin/'+cc,'-std=c++20','-I'+d+'/src','-c',d+'/src/'+u]} for u in units],open(d+'/cdb.json','w'))
def sh(a): return subprocess.run(a,capture_output=True,text=True,env=E)
r=sh([S,'migrate','run','--db',d+'/cdb.json','--from','legacy','--to','acme','--store',d+'/store','--owned',d+'/src','--readonly',d+'/src/dep','--policy',d+'/pol','--summary',d+'/s.json','--patch',d+'/p.patch','--declared',d+'/d.decl','--relative-to',d+'/src','-j','1']+(['--site-ladders','--judge-rounds','20'] if mode=='lad' else []))
o=dict(prog=n,mode=mode,bin=lab,exit=r.returncode)
if r.returncode or not os.path.exists(d+'/s.json'): o['err']=r.stderr.strip()[-160:]; print(json.dumps(o)); sys.exit()
s=json.load(open(d+'/s.json')); shutil.copytree(d+'/src',d+'/post')
patch=open(d+'/p.patch').read()
if patch: 
    a=subprocess.run(['patch','-s','-p0','-i',d+'/p.patch'],cwd=d+'/post',capture_output=True,text=True)
    if a.returncode: o['patchfail']=a.stdout[-200:]
o['published']=bool(patch); o['stop']=s.get('stop_reason'); o['state']=s.get('plan_state'); o['pins']=s.get('pins_added')
o['diff']=[l for l in patch.split('\n') if l[:1] in '+-' and l[:3] not in('+++','---')]
def build(x):
    src=[x+'/'+u for u in units]
    if not any('main()' in t for t in pre.values()): open(d+'/z.cpp','w').write('int main() { return 0; }\n'); src.append(d+'/z.cpp')
    objs=[]
    for i,u in enumerate(src):
        q=sh([cc,'-std=c++20','-w','-I'+x,'-c',u,'-o',f'{d}/{i}.o'])
        if q.returncode: return 'REJECT '+q.stderr[:200]
        objs.append(f'{d}/{i}.o')
    q=sh([cc]+objs+['-o',d+'/prog'])
    if q.returncode: return 'NOLINK '+' '.join(re.findall(r'undefined reference to .*',q.stderr))[:120]
    return sh([d+'/prog']).returncode
o['pre']=build(d+'/src'); o['post']=build(d+'/post'); o['verify']='-'
if patch:
    q=sh([S,'parse','-j','1','--db',d+'/cdb.json','--store',d+'/vs','--owned',d+'/src','--readonly',d+'/src/dep']); pl=[l[5:].strip() for l in q.stdout.splitlines() if l.startswith('plan ')]
    if pl:
        q=sh([S,'verify','--round','1','--findings','100','-j','1','--plan',pl[0],'--store',d+'/vs','--declared',d+'/d.decl','--root',d+'/src','--post',d+'/post','--report',d+'/v.json'])
        o['verify']=json.load(open(d+'/v.json'))['verdict'] if os.path.exists(d+'/v.json') else 'ERR '+q.stderr[-200:]
    else: o['verify']='PARSE '+q.stderr[-200:]
l=s.get('site_ladders')
if not isinstance(l,dict): l=next((x['site_ladders'] for x in s['rounds'] if isinstance(x.get('site_ladders'),dict)),{})
o['blame']=[[ [x.get('reason'),x.get('blame'),json.dumps(x.get('target'))[:160],str((x.get('evidence') or {}).get('message') or '')[:110]] for x in b.get('refutations') or []] for b in l.get('blame') or []] if isinstance(l,dict) else []
o['jr']=len(o['blame']); o['rounds']=len(s['rounds'])
print(json.dumps(o))
