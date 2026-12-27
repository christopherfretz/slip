# usage: turn.py [write]; publishes/loss rows of wp622_programs from the measured C++23 runs of merge B
import json,glob,sys,os,collections
S='$BUILD/622-scratch/'; R={}
for t in('b636a','b636','b636d'):
    if os.path.exists(S+t+'.jsonl'):
        for d in map(json.loads,open(S+t+'.jsonl')):
            if d['std']=='23': R[d['case'],d['mode']]=d
D='$BUILD/wt/622x/crates/slip_cli/tests/migrate_run/wp622_programs/'
n=0; miss=[]; seen=set()
for f in sorted(glob.glob(D+'*.txt')):
    out=[]; case=None; head=False
    for l in open(f).read().split('\n'):
        if l.startswith('=== '): case=l[4:]; head=True; seen.add(case)
        if l.startswith('--- '): head=False
        if head and case and (l=='publishes' or l.startswith('publishes ')):
            rs=[R.get((case,m)) for m in('judged','ladders','ordinary')]
            if None in rs: miss.append(case)
            else:
                pub=[d['mode'] for d in rs if d['state']!='nothing']; new=('publishes '+' '.join(pub)).rstrip()
                if new!=l.rstrip(): n+=1; print(os.path.basename(f),case,'|',l,'->',new)
                l=new if pub else l if l.strip()=='publishes' else 'publishes'
        if head and l.startswith('loss '):
            m=l.split()[1].rstrip(':'); d=R.get((case,m))
            if d and d['state']!='nothing': print('   no loss any more',case,m); continue
        out.append(l)
    if len(sys.argv)>1: open(f,'w').write('\n'.join(out))
print('changed',n,'of',len(seen),'missing',len(miss),miss[:5])
