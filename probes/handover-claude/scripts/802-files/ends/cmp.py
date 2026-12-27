# cmp.py <ff.sh out by main's binary> <ff.sh out by the port's binary> [out.tsv]: per reader of one image, main's verdict, the port's verdict, and the rows whose certificate only the port lacks
import json,sys,glob,os,re,collections
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
F=re.compile(r'FindFirstPrinter<')
def load(o):
    d={}
    for p in glob.glob(o+'/one/*.json'):
        b=os.path.basename(p)[:-5]; m=re.search(r'^peak_rss \d+ (.*)$',open(o+'/one/'+b+'.log').read(),re.M); r=json.load(open(p))
        v=([m_['verdict'] for m_ in r.get('migration_verdicts',[])] or ['no verdict'])[0]
        d[m.group(1) if m else b]=(v,r['findings']['groups'])
    return d
M,P=load(sys.argv[1]),load(sys.argv[2]); T=collections.Counter(); L=collections.defaultdict(list); names=collections.Counter(); rd=collections.defaultdict(set); mu=pu=0
rows=[]
for f in sorted(set(M)|set(P)):
    if f not in M or f not in P: rows.append((f,'only one binary has it')); T['only one binary has it']+=1; continue
    (mv,mg),(pv,pg)=M[f],P[f]; T[('main '+mv,'port '+pv)]+=1
    U=lambda g:{x['name']:x for x in g if x['kind']=='derived_indeterminate'}
    a,b=U(mg),U(pg); mu+=len(a); pu+=len(b); new=[b[n] for n in b if n not in a]; gone=[n for n in a if n not in b]
    form=[x for x in new if F.search(x['name'])]; oth=[x for x in new if not F.search(x['name'])]
    ch=lambda g:{(x['kind'],x['name']) for x in g if x['kind']!='derived_indeterminate'}
    rows.append((f,mv,pv,len(a),len(b),len(new),len(gone),len(form),sum(x['pre']!=x['post'] for x in form),sum(x['pre']!=x['post'] for x in new),len(ch(mg)),len(ch(pg)),len(ch(pg)-ch(mg))))
    for x in new:
        n=re.sub(r'<.*','',x['name'].replace('operator<','operator_')).strip(); n=re.sub(r'\(.*','',n); names[n]+=1; rd[n].add(f)
print('readers',len(rows),'undecided rows main',mu,'port',pu)
for k,v in sorted(T.items(),key=str): print(v,k)
print('rows that only the port leaves undecided: rows, readers, name')
for n,c in sorted(names.items(),key=lambda t:-len(rd[t[0]]))[:40]: print(c,len(rd[n]),n)
if len(sys.argv)>3:
    with open(sys.argv[3],'w') as o:
        o.write('reader\tmain\tport\tundecided main\tundecided port\tnew\tgone\tnew of the form\tof them different\tnew different\tother findings main\tother findings port\tother findings only port\n')
        for r in rows: o.write('\t'.join(map(str,r))+'\n')
