"""idv.py <label> <std> <cdb.json> [jobs]: identity verify of a database (every command with -std= replaced by <std>): plain and derived indeterminate
findings per cause: readers, keys. Uses main's binary. Report kept as idv/<label>.json"""
import json,sys,subprocess,pathlib,shlex,shutil,re,collections,time
label,std,cdb=sys.argv[1:4]; J=sys.argv[4] if len(sys.argv)>4 else '4'
S='$BUILD/616-scratch/slip-head-rel'; r=pathlib.Path('$BUILD/616-scratch/idvh')/label
if r.exists(): shutil.rmtree(r)
r.mkdir(parents=True); db=json.load(open(cdb))
for e in db:
    a=e.pop('arguments',None) or shlex.split(e.pop('command'))
    if std!='own': a=[('-std='+std if x.startswith('-std=') and ('+' in x) else x) for x in a]
    e['arguments']=a
(r/'cdb.json').write_text(json.dumps(db))
def sh(a):
    p=subprocess.run([str(x) for x in a],capture_output=True,text=True,errors='replace'); return p
t=time.time(); a=sh([S,'parse','-j',J,'--db',r/'cdb.json','--store',r/'store'])
(r/'parse.log').write_text(a.stdout+a.stderr); t1=time.time()-t
plan=next(l[5:].strip() for l in a.stdout.splitlines() if l.startswith('plan '))
v=sh([S,'verify','-j',J,'--plan',plan,'--store',r/'store','--findings','1000000','--report',r/'rep.json']); (r/'verify.log').write_text(v.stdout[-3000:]+v.stderr[-3000:])
j=json.loads((r/'rep.json').read_text()); g=j['findings']['groups']
C=collections.defaultdict(lambda:[0,0,collections.Counter()])
for x in g:
    k=(x['kind'],x.get('cause')); C[k][0]+=1; C[k][1]+=x['observers']; C[k][2][(x.get('name') or '')[:90]+' @ '+(x.get('file') or '')[-60:]]+=1
print('##',label,std,len(db),'commands; parse',round(t1),'s; verify',round(time.time()-t-t1),'s;',j['verdict'],{k:v for k,v in j['observers'].items() if v},'findings',j['findings']['total'],'listed',j['findings']['listed'])
for k,v in sorted(C.items(),key=lambda q:(q[0][0],-q[1][1])):
    print(f'  {k[0]:22} {str(k[1]):58} distinct keys {v[0]:6}  reader x key {v[1]:7}')
    if not k[0].startswith('derived'):
        for n,c in v[2].most_common(4): print('         ',c,n)
for x in j['causes']: print('   cause',x['cause'],'keys',x['groups'],'readers',x['observers'])
shutil.rmtree(r/'store',ignore_errors=True)
