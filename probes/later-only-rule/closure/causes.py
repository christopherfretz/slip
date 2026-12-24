"""causes.py <slip> <store> <out.json> : for each reader that is not verified, the checks that keep `substitution/row-unresolved`.

Reads the verdicts in the store with `slip dump`. `keys` are the undecided checks, `other` are findings that are a real difference."""
import collections as C,glob,json,re,subprocess,sys
from concurrent.futures import ThreadPoolExecutor
S,ST,OUT=sys.argv[1:4]
def place(f):
    w=f['where']['pre']; return w['file'].split('/')[-1]+':'+str(w['line'])+' '+re.sub(r'<.*','',re.sub(r'^bindings in (the satisfaction of )?','',f['name']))[:80]
def one(p):
    s=json.loads(subprocess.run([S,'dump',p],capture_output=True).stdout)['sections']; F=s['verdict'].get('findings') or []; c=s.get('causes') or {'names':[],'findings':[]}
    bad={i for i,n in enumerate(c['names']) if 'row-unresolved' in n}
    return dict(reader=s['header']['observer'],main=[i['path'] for i in s['inputs'] if i['path'].endswith(('.cpp','.c','.cc'))][-1:],
        keys=sorted({F[q['finding']]['key'] for q in c['findings'] if q['cause'] in bad}),other=[f['kind']+' '+f['name'][:80] for f in F if 'ndeterminate' not in f['kind']],
        names={f['key']:place(f) for q in c['findings'] if q['cause'] in bad for f in [F[q['finding']]] if f['where'] and f['where']['pre']},causes=C.Counter(c['names'][q['cause']] for q in c['findings']))
fs=glob.glob(ST+'/shards/*/verify.*/*.shard')
with ThreadPoolExecutor(10) as e: R=list(e.map(one,fs))
json.dump(R,open(OUT,'w')); K=set().union(*(r['keys'] for r in R)); print(len(K),'undecided checks,',len(K-set().union(*(r['names'] for r in R))),'of them without a place in the store')
print(len(R),'readers,',sum(not r['keys'] for r in R),'without an undecided check')
