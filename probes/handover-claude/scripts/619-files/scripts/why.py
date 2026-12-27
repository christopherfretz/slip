"""why.py <level> <header>...: for every unresolved row in a completed, not diverged satisfaction key whose key is not certified, what the account holds."""
import subprocess,sys,re,collections
from concurrent.futures import ThreadPoolExecutor
K='$BUILD/target/619t/kilnpp/release/kiln++'; L=sys.argv[1]
def one(h):
    f=f'$BUILD/619-scratch/hdr/five/w_{re.sub(chr(92)+"W","_",h)}_{L}.cpp'; open(f,'w').write(f'#include <{h}>\nint main(){{return 7;}}\n')
    d=subprocess.run(['nice','-n','10',K,'--gcc-install-dir=/usr/lib/gcc/x86_64-linux-gnu/13','-std=c++23','-fclang-compat='+L,'-w','-fsyntax-only','-fkiln-written-ref-keys','-fkiln-dump-written-refs',f],capture_output=True,text=True).stdout
    acct={};own=collections.defaultdict(collections.Counter);dele=collections.defaultdict(set);unres=set()
    for l in d.splitlines():
        if l.startswith('keys  key='):
            b=l[10:]
            m=re.match(r'(.*) rows=\d+ unaccounted=(\S+)(.*)$',b)
            if m: acct[m[1]]=(m[2],m[3]); continue
            m=re.match(r'(.*?) (unaccounted-[a-z-]+|unlinked[a-z-]*)=(.*)$',b)
            if m: own[m[1]][m[2]+(' '+' '.join(m[3].split(' ')[1:3]) if 'silent' in m[2] else '')]+=1 if 'misses' not in m[2] else int(m[3]) ; continue
            m=re.match(r'(.*?) delegation=(.*)$',b)
            if m: dele[m[1]].add(m[2].split(' [')[0])
        elif '(unresolved)' in l and ' key=sat:' in l:
            k=l.split(' key=')[1]; k=re.split(r' (?:how=|adl-ns=|adl-cls=|adl-enum=|adl-bring=|routes=|naming=|udir=|unsatisfied|failed|obj=)',k)[0]; unres.add(k)
    C=collections.Counter(); ex={}
    for k in unres:
        a=acct.get(k)
        if not a: C['?key']+=1; ex['?key']=k; continue
        if 'cert=0' not in a[1] or 'diverged' in a[1]: C['cert=1' if 'cert=1' in a[1] else 'diverged']+=1; continue
        if a[0]!='0': t='own: '+', '.join(sorted(re.sub(r' .*','',x) for x in own[k])) 
        else: t='below: '+', '.join(sorted({re.sub(r' .*','',x) for z in dele[k] for x in own.get(z,{})})) 
        C[t]+=1; ex[t]=k
    return h,C,ex
T=collections.Counter()
with ThreadPoolExecutor(3) as e:
    for h,C,ex in e.map(one,sys.argv[2:]):
        print(h,dict(C)); T+=C
        for t,k in ex.items(): print('     ',t,'|',k[:230])
print('sum',T)
