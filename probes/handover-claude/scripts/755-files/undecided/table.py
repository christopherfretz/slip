# table.py <rows.jsonl> <out dir>: undecided rows by cause + declaring place; the blocking ones (the landed rules do not waive the cause) apart from the waived
import json,sys,re,collections as C
R=[json.loads(l) for l in open(sys.argv[1])]; O=sys.argv[2]
W={'unaccounted substitution/'+x for x in('unaccounted','diverged','delegation-unlinked','unkeyed','row-miss')}|{'unaccounted kiln/spec-row-miss'}
def causes(x):  # the row's causes that no landed rule waives; none: its waived ones
    a=[c for c in x[5].split('; ') if c]
    if not a: a=['unaccounted substitution/unkeyed' if 'unkeyed' in x[3] else 'NO CAUSE']
    b=[c for c in a if c not in W]; return bool(b),b or a[:1]
def group(f,n):
    if not f: return 'other'
    if '/usr/include/' in f or '/gcc/' in f: return 'libstdc++ 13' if '/c++/' in f else 'other (C library)'
    if '/third-party/' in f: return 'other (gtest)'
    return "LLVM's .cpp files" if f.endswith(('.cpp','.c','.cc')) else "LLVM's own headers"
def place(x):
    f,l=x[1],x[2]; s=re.sub(r'^.*?/(src/llvm|src/third-party|build)/',lambda m:'' if m[1]=='src/llvm' else m[1].split('/')[-1]+'/',f) if '/corpus' in f else f.replace('/usr/include/c++/13/','')
    return f'{s}:{l}' if f and l else x[3]
T=C.defaultdict(lambda:[set(),0,set(),C.Counter()])  # (blocking, cause, place, group) -> readers, rows, keys, example names
B={}  # reader -> set of its blocking (cause, place)
A={}  # reader -> set of all (cause, place)
for r in R:
    b=set(); a=set()
    for x in r['rows']:
        k,cs=causes(x)
        for c in cs:
            p=(c.replace('unaccounted ',''),place(x)); t=T[(k,*p,group(x[1],x[3]))]; t[0].add(r['reader']); t[1]+=1; t[2].add(x[0]); t[3][re.sub(r'<.*','<...>',x[3]) if x[4]!='operands' else x[3]]+=1; a.add(p); (b.add(p) if k else None)
    B[r['reader']]=b; A[r['reader']]=a
KNOWN=lambda c,p: c=='substitution/row-unresolved' and p.split(':')[0] in('compare','concepts','bits/iterator_concepts.h') or c=='spelling/decltype' and p=='bits/ranges_util.h:466'
if __name__=='__main__':
    with open(O+'/table.txt','w') as o:
        P=lambda *a,**k:print(*a,file=o,**k)
        for k,t in((True,'BLOCKING: a cause that no landed rule waives (what the equal-rows rule was needed for)'),(False,'WAIVED by the landed rules (undecided, but they do not refuse a reader)')):
            L=[(key,v) for key,v in T.items() if key[0]==k]
            P('=====',t); P('distinct places',len({key[2] for key,_ in L}),'lines (cause + place)',len(L),'causes',len({key[1] for key,_ in L}),'rows',sum(v[1] for _,v in L),'distinct keys',len(set().union(*[v[2] for _,v in L])))
            for g in sorted({key[3] for key,_ in L},key=lambda g:(g[:3]!='lib',g)):
                G=sorted([(key,v) for key,v in L if key[3]==g],key=lambda x:(-len(x[1][0]),-x[1][1])); P(f'--- {g}: {len({key[2] for key,_ in G})} places; readers, rows, distinct keys, cause, place, most frequent name')
                for key,v in G: P(len(v[0]),v[1],len(v[2]),key[1],key[2],v[3].most_common(1)[0][0][:120],'[known from the slice]' if KNOWN(*key[1:3]) else '',sep='\t')
