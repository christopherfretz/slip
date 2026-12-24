"""count_unaccounted.py <kiln++> <database> <report.json> <out.json> [reader substring]
Per reader of the report that is not strict: the satisfaction checks of the front end's record that are unsatisfied, count an unaccounted name,
have no certificate, and hold no unresolved row. A digest that refuses only for unresolved rows accepts such a check by outcome."""
import collections as C,json,os,re,subprocess,sys
from concurrent.futures import ThreadPoolExecutor
K,DB,REP,OUT=sys.argv[1:5]; only=sys.argv[5] if len(sys.argv)>5 else ''
x=json.load(open(REP)); J={os.path.normpath(os.path.join(q['directory'],q['file'])):q for q in json.load(open(DB))}
by=x.get('verified_by_outcome'); by={q['observer'] for q in by} if isinstance(by,list) else set(); R=[(q['main'],q['observer'] in by) for q in x['not_verified'] if only in q['main']]
short=lambda s: re.sub(r'(?:[^\s;<>,@]*/)+','',s)
def one(r):
    f,acc=r; q=J[f]; a=q['arguments']; k=[y for y in a[1:] if re.match(r'-(I|D|std|isystem|include)',y) or y.startswith('--gcc')]
    p=subprocess.Popen(['nice','-n','5',K,*k,'-fclang-compat=22','-w','-fsyntax-only','-fkiln-written-ref-keys','-fkiln-dump-written-refs',f],cwd=q['directory'],stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,errors='replace')
    H,S,U={},C.defaultdict(set),set(); err=''
    for l in p.stdout:
        l=l.rstrip('\n')
        if l.startswith('keys  key=sat:'):
            m=re.match(r'keys  key=(.*?) (rows=\d+ .*|skipped=.*|skipped-at=.*|delegation=.*|unaccounted-\S+=.*)$',l)
            if not m: continue
            if m[2].startswith('rows='): H[m[1]]=m[2]
            elif m[2].startswith('skipped-at=') or m[2].startswith('unaccounted-'): S[m[1]].add(short(m[2]))
        elif '(unresolved)' in l and ' key=sat:' in l: U.add(l.split(' key=',1)[1])
        elif re.match(r'\S+: (fatal )?error: ',l): err=err or l[:200]
    p.wait(); fail=set()
    for t in U:
        i=len(t)
        while i>0:
            if t[:i] in H: fail.add(t[:i]); break
            i=t.rfind(' ',0,i)
        else: err=err or 'unmatched '+t[:150]
    c,n,pl=0,C.Counter(),C.Counter()
    for k,v in H.items():
        m=re.search(r'unaccounted=(\d+)',v)
        if m and int(m[1])>0 and 'unsatisfied' in v and 'cert=0' in v and k not in fail:
            c+=1; n[short(k.split('<',1)[0])]+=1
            for s in S.get(k) or {'no place'}: pl[s]+=1
    return dict(main=f,accepted=acc,checks=c,sat=len(H),concepts=n,places=pl,rc=p.returncode,err=err)
with ThreadPoolExecutor(12) as e: Z=list(e.map(one,R))
json.dump(Z,open(OUT,'w'))
print('readers',len(Z),'failed',sum(z['rc']!=0 for z in Z),'with an error text',sum(bool(z['err']) for z in Z),[z['err'] for z in Z if z['err']][:2])
for t,W in (('all',Z),('accepted by outcome',[z for z in Z if z['accepted']]),('refused',[z for z in Z if not z['accepted']])):
    print(t,len(W),'readers; with at least one such check',sum(z['checks']>0 for z in W),'; checks',sum(z['checks'] for z in W))
for w in('concepts','places'):
    T,N=C.Counter(),C.Counter()
    for z in Z:
        T.update(z[w])
        for q in z[w]: N[q]+=1
    print('top 10',w); [print('  ',n,'checks in',N[p],'readers',p[:160]) for p,n in T.most_common(10)]
