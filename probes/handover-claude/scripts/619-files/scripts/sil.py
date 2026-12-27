import re,subprocess,collections,sys
from concurrent.futures import ThreadPoolExecutor
K='$BUILD/target/619t/kilnpp/release/kiln++'
def one(j):
    h,L=j; f=f'$BUILD/619-scratch/probe3/h/s_{h}_{L}.cpp'; open(f,'w').write(f'#include <{h}>\n')
    d=subprocess.run(['nice','-n','10',K,'--gcc-install-dir=/usr/lib/gcc/x86_64-linux-gnu/13','-std=c++23','-fclang-compat='+L,'-w','-fsyntax-only','-fkiln-written-ref-keys','-fkiln-dump-written-refs',f],capture_output=True,text=True).stdout
    C=collections.Counter(); 
    for l in d.splitlines():
        m=re.match(r'keys  key=sat:([\w:]+)@\S+?<.* unaccounted-silent=(\S+) (.*)$',l)
        if m: C[m[1].split('::')[-1]+' '+m[2]+' '+m[3]]+=1
    return h,L,C
with ThreadPoolExecutor(4) as e:
    T=collections.defaultdict(collections.Counter)
    for h,L,C in e.map(one,[(h,L) for h in('string','ranges','algorithm','format','chrono','iterator','memory','filesystem') for L in('19','22')]):
        for k,v in C.items(): T[k][h+L]+=v
for k,v in T.items(): print(k,sum(v.values()),len(v))
