"""lost.py <old kiln++> <new kiln++> <programs.jsonl> <name...> : for a program, the checks with a failed lookup that the old front end certifies and
the new one does not, grouped by concept, with the places the new one lists as skipped. C++23, libstdc++ 13 (GCC in the environment changes it)."""
import collections as C,json,os,re,subprocess,sys,tempfile
GD='--gcc-install-dir='+os.environ.get('GCC','/usr/lib/gcc/x86_64-linux-gnu/13'); P={q['name']:q for l in open(sys.argv[3]) for q in [json.loads(l)]}
def load(K,d):
    p=subprocess.run([K,GD,'-std=c++23','-fclang-compat=22','-w','-fsyntax-only','-fkiln-written-ref-keys','-fkiln-dump-written-refs','m.cpp'],cwd=d,capture_output=True,text=True,errors='replace'); D={}; S=C.defaultdict(list); U=set()
    for l in (p.stdout+p.stderr).splitlines():
        m=re.match(r'keys  key=(sat:.*?) (?=rows=|skipped|place|root|made|unacc)(.*)',l)
        if m:
            if m[2].startswith('rows='): D[m[1]]=m[2]
            elif 'skipped-at' in m[2]: S[m[1]].append(m[2])
        elif '(unresolved)' in l:
            m=re.search(r'key=(sat:.*?>)(?= |$)',l); U.add(m[1]) if m else None
    return D,S,U
for n in sys.argv[4:]:
    with tempfile.TemporaryDirectory() as d:
        open(d+'/d.h','w').write(P[n]['dep']); open(d+'/m.cpp','w').write(('#include "d.h"\n' if P[n]['dep'] else '')+P[n]['before']); a,b=load(sys.argv[1],d),load(sys.argv[2],d)
    T=C.Counter()
    for k,v in a[0].items():
        if 'cert=1' in v and 'cert=0' in b[0].get(k,'') and k in b[2]: T[re.sub(r'<.*','',k).split('/')[-1],tuple(re.sub(r'\S*/','',x) for x in b[1][k])]+=1
    print('==',n,'checks',len(a[0]),len(b[0]),'lost',sum(T.values())); [print('  ',c,q) for q,c in T.most_common(12)]
