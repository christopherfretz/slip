# ff.py <out of ff.sh> [cols.txt of main's half]: per reader, the rows that the form "bare parameter behind a failed argument" of FindFirstPrinter leaves undecided
import json,sys,glob,os,re
o=sys.argv[1]; main={}
if len(sys.argv)>2:
    for l in open(sys.argv[2]):
        f=l.rstrip('\n').split('\t'); main[f[0]]=f[1]
def norm(s):
    s=s.replace('operator<<','operator_shl').replace('operator<','operator_lt').replace('->','_>').replace('operator>>','operator_shr').replace('operator>','operator_gt').replace('>=','_ge').replace('<=','_le'); o='';d=0
    for c in s.split(' for <')[0]:
        if c=='<': d+=1
        elif c=='>': d=max(0,d-1)
        elif d==0: o+=c
    return re.sub(r'\(.*|\brequires\b.*','',o.replace('bindings in ','')).strip()[:120]
FORM=re.compile(os.environ.get('FORM',r'bindings in the match of .*FindFirstPrinter<')); n={}; out=[]; tot={}; cen={}; seen={}
names={}
for q in glob.glob(o+'/one/*.log'):
    m=re.search(r'^peak_rss \d+ (.*)$',open(q).read(),re.M)
    if m: names[os.path.basename(q)[:-4]]=m.group(1)
for p in sorted(glob.glob(o+'/one/*.json')):
    r=json.load(open(p)); g=r['findings']['groups']; nm=os.path.basename(p)[:-5]; nm=names.get(nm,nm)
    v=[m['verdict'] for m in r.get('migration_verdicts',[])]; assert r['findings']['total']==r['findings']['listed']
    k=(v or ['no verdict'])[0]; tot[k]=tot.get(k,0)+1
    und=[x for x in g if x['kind']=='derived_indeterminate']; F=[x for x in und if FORM.search(x['name'])]; K={x['key'] for x in F}; by={x['key']:x for x in g}
    def under(x):  # the chain of `outer` ends in a row of the form
        seen=set()
        while x and x['key'] not in seen:
            seen.add(x['key'])
            if x['key'] in K: return True
            k=x.get('outer')
            if k in K: return True
            x=by.get(k)
        return False
    other=[x for x in g if x['kind']!='derived_indeterminate' and not under(x)]; below=[x for x in g if x['kind']!='derived_indeterminate' and under(x)]
    differ=[x for x in F if x['pre']!=x['post']]; und2=[x for x in und if x not in F]; und2d=[x for x in und2 if x['pre']!=x['post'] and not under(x)]
    m=main.get(nm,'not known')
    if not F: c='the form does not occur'
    elif main and m=='not known': c='(-) not a reader of main\'s run'
    elif main and m not in('verified','verified_by_outcome'): c='(c) lost the certificate, held on main too'
    elif 'verified_by_outcome' in v: c='(0) lost the certificate, accepted already with equal undecided rows'
    elif other or und2d: c='(c) lost the certificate, held for another row in this binary'
    elif differ: c='(b) held until WP-799: a row of the form differs'
    elif below: c='(b2) held until WP-799: rows of the form equal, but changed rows below them'
    else: c='(a) lost the certificate, could still be accepted by the comparison (rows equal)'
    if F and main: c+=' | on main: '+m
    only=bool(F) and not und2; n.setdefault(c,[0,0]); n[c][0]+=1; n[c][1]+=only
    for x in und: q=norm(x['name']); cen.setdefault(q,[0,0,0]); cen[q][0]+=1; cen[q][1]+=x['pre']!=x['post']; seen.setdefault(q,set()).add(nm)
    out.append((c,nm,v,m,len(F),len(differ),len(below),len(other),len(und2),only))
print('readers',sum(tot.values()),'by verdict of the port on this image',tot)
for c,(k,q) in sorted(n.items()): print(f'{c}: {k} readers, in {q} the form is the only undecided row')
with open(o+'/ff.txt','w') as f:
    f.write('class\treader\tverdict port\tverdict main\tform rows\tof them different\tchanged below\tother findings\tother undecided\tonly undecided\n')
    for r in sorted(out): f.write('\t'.join(map(str,r))+'\n')
print('undecided rows by name: rows, of them different, readers')
for q,v in sorted(cen.items(),key=lambda t:-len(seen[t[0]]))[:40]: print(v[0],v[1],len(seen[q]),q)
