import json,subprocess,os,re,shutil,sys,glob
os.environ['SLIP_HARNESS']='1'
for v in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO'): os.environ.pop(v,None)
B={'main':'$BUILD/results/slip-main-778508034c','port':'$BUILD/802-scratch/bin/slip-802trial'}
R={}
for F in sorted(glob.glob('$BUILD/target/802t/tmp/wp053-failed-lookup-*')):
    n=re.sub(r'-\d+-\d+$','',F.split('lookup-')[1])
    for b,s in B.items():
        D=f'$BUILD/802-scratch/fl/{b}-{n}'
        if not os.path.exists(D):
            os.makedirs(D)
            for x in('s','post'): shutil.copytree(f'{F}/{x}',f'{D}/{x}')
            shutil.copy(f'{F}/rule.txt',D)
            open(D+'/cdb.json','w').write(open(F+'/cdb.json').read().replace(F,D))
        run=lambda a:subprocess.run([s]+a,cwd=D,capture_output=True,text=True,timeout=100)
        o=run('parse --db cdb.json --store store -j 2 --owned s --readonly s/dep'.split())
        m=re.search(r'^plan (\S+)',o.stdout,re.M)
        if not m: print(n,b,'no plan',o.stderr[:300]); continue
        im=['--root',D+'/s','--post',D+'/post']
        d=run(['declare','--plan',m[1],'--store','store','--from','rule.txt','--out','d.decl']+im+'--owned s --readonly s/dep'.split())
        if d.returncode: print(n,b,'declare',d.stderr[:300]); continue
        run(['verify','--plan',m[1],'--store','store','-j','2']+im+'--declared d.decl --findings 1000 --report report.json'.split())
        r=json.load(open(D+'/report.json')); said={}
        base=lambda x:x['main'].split('/')[-1]
        for q in r.get('not_verified',[]): said[base(q)]='REFUSED '+', '.join(sorted(f"{w['cause']} {w['keys']}" for w in q.get('not_waived',[])))
        for q in r.get('verified_by_outcome',[]): said[base(q)]='ok by outcome'
        for p in sorted(os.path.basename(x) for x in glob.glob(D+'/s/*.cpp')): R.setdefault((n,p),{})[b]=said.get(p,'ok verified')
flip=[k for k,v in R.items() if v.get('main','?')[:2]!=v.get('port','?')[:2]]
print('programs',len(R),'flips',len(flip))
for k in flip: print('FLIP',k,R[k])
import collections
c=collections.Counter((v.get('main'),v.get('port')) for v in R.values())
for (a,b),n in c.most_common(): print(n,'same' if a==b else 'WORD',a,'|',b)
json.dump({'/'.join(k):v for k,v in R.items()},open('ends.json','w'),indent=1)
