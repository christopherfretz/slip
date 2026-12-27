# mainrows.py <run dir> <verify round dir name> <out.json> [j]: MAIN's own verdict from the records on the image that round judged, read from the round's shards with `slip dump` (no judging). Per reader: verdict kind, waived, counts by kind, the names of the undecided rows
import json,sys,glob,os,subprocess,concurrent.futures as F
d,rd,out=sys.argv[1:4]; j=int(sys.argv[4]) if len(sys.argv)>4 else 6; S=os.environ.get('SLIP','$BUILD/results/slip-main-778508034c')
have=json.load(open(out)) if os.path.exists(out) else {}
def one(p):
    n=os.path.basename(p)[:-6]
    if n in have: return n,have[n]
    r=subprocess.run(['nice','-n','10',S,'dump',p],capture_output=True,env={**os.environ,'SLIP_HARNESS':'1'})
    if r.returncode: return n,None
    s=json.loads(r.stdout)['sections']; c={x['name']:x['value'] for x in s.get('counters',[]) if x['name'].startswith('verify.')}; v=s.get('verdict') or {}
    return n,{'status':s['outcome']['status'],'kind':v.get('kind'),'total':v.get('total'),'counts':{k[16:]:x for k,x in c.items() if k.startswith('verify.findings.') and x},'outcome':{k:x for k,x in c.items() if k.startswith('verify.outcome')},
      'by_outcome':bool(s.get('by_outcome')),'listed':len(v.get('findings',[])),'und':[[f['key'],f['pre']==f['post'],f['name']] for f in v.get('findings',[]) if f['kind']=='derived_indeterminate'],'other':[[f['kind'],f['key'],f['name']] for f in v.get('findings',[]) if f['kind']!='derived_indeterminate']}
P=[p for a in d.split(',') for p in glob.glob(f'{a}/store/shards/*/{rd}/*.shard')+glob.glob(f'{a}/shards/*/{rd}/*.shard')]
with F.ThreadPoolExecutor(j) as ex: have.update({n:r for n,r in ex.map(one,P) if r})
json.dump(have,open(out,'w'))
import collections
print('shards',len(P),'read',len(have),collections.Counter((r['status'],r['kind'],'by_outcome' if r['by_outcome'] else '-',tuple(sorted(r['counts']))) for r in have.values()), 'outcome counters',collections.Counter(tuple(sorted(r['outcome'])) for r in have.values()),'cut lists',sum(r['listed']!=r['total'] for r in have.values() if r['total'] is not None))
