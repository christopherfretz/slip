"""dbs.py: the three databases and the ownership arguments of the count (registry entries of bench/targets.toml)."""
import json,re,collections,os,tomllib
B='$BUILD/corpus/llvm$BUILD'; R='$BUILD/corpus/llvm/'; O='$BUILD/707-scratch/count/'
T=tomllib.load(open('$BUILD/wt/707/bench/targets.toml','rb')); full=json.load(open(B+'/compile_commands.json'))
D=collections.defaultdict(set)
for l in open(B+'/CMakeFiles/Makefile2'):
    m=re.match(r'(\S+/CMakeFiles/[^/ ]+\.dir)/all: (\S+/CMakeFiles/[^/ ]+\.dir)/all$',l)
    if m: D[m[1]].add(m[2])
def closure(names):
    st=[k for k in set(D)|{x for v in D.values() for x in v} if k.rsplit('/',1)[-1][:-4] in names]; assert len(st)==len(names),st; seen=set()
    while st:
        t=st.pop()
        if t not in seen: seen.add(t); st+=D[t]
    return [e for e in full if e['output'].split('.dir/')[0]+'.dir' in seen]
sample={json.loads(l)['file'] for l in open('$BUILD/results/dyninst/all17.jsonl')}; seen=set(); s=[]
for e in full:
    if e['file'] in sample and e['file'] not in seen: seen.add(e['file']); s.append(e)
sup=T['support']; dep=T['tp']['dependency-stays']
for n,db,t in (('support',closure(['SupportTests','LLVMCore']),sup),('depstays',closure(['TargetParserTests','SupportTests']),dep),('sample',s,sup)):
    json.dump(db,open(O+n+'.json','w')); a=[]; reb=t.get('rebuilt',sup['rebuilt'])
    for k,v in (('--owned',t['owned']+t.get('generated',[])),('--readonly',t['readonly']),('--rebuilt',reb)):
        for p in v: assert os.path.exists(R+p),p; a+=[k,R+p]
    open(O+n+'.args','w').write('\n'.join(a)+'\n'); print(n,len(db),'commands',len({e['file'] for e in db}),'files')
