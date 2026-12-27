exec(open('$BUILD/622-scratch/r4/casesf10.py').read())
import json
S='$BUILD/622-scratch/'
rd=lambda t:{(d['case'],d['mode']):d['state'] for d in map(json.loads,open(S+t+'.jsonl')) if d['std']=='20'}
import sys
R,M,O=rd(sys.argv[1]),rd('r4-main'),rd('r4-917')
SPLIT="check 4.6 cannot tell this split from the wrong one; the record is WP-675's"
BIND="the definition stays, and a call that argument-dependent lookup may extend has no edit, so the use cannot reach it"
ORDER='const-dest const-global body-dest body-global ro-use-dest ro-use-global const-old-only body-old-only adl-dest adl-global adl-old-only var-dest var-global body-other body-dest-nested body-late-dest body-late-global adl-owned-global body-nested body-using-dest'.split()
HELD=ORDER[:11]
out=["""A read-only header declares the function or variable in the old root, and a
template that moves uses it. The owned definition is in the old root.

Where the header declares it in the old root only, the definition stays there.
Where another declaration is outside the old root, the definition moves with
its use: if it stayed, the use would find the other declaration, for which GCC
has no constant value and no definition. That image is right for most programs
here and wrong for `mu-ro-use-dest` and `mu-ro-use-global`, whose header uses the
old declaration too. The namespaces that declare and define the function are the
same in both kinds, so verify refuses both, and the judged control and the
ladders publish nothing. These losses are pinned, not wanted.

For the programs with a line `stay legacy::...` in their comment there is a right
image in which the definition stays and the template that uses it stays with it.
The row `ordinary_lookup` of the plan pairs the two. Ordinary mode follows it;
the judged control and the ladders only record it (`slip_reduce/src/fold.rs`).
Finding that hold is for a later check of what g++ emits.
"""]
for n in ORDER:
    c=CASES[n]['files']; modes=('judged','ladders','ordinary')
    pub=[m for m in modes if R[n,m]=='same']; assert not any(R[n,m]=='WRONG' for m in modes)
    val=43 if n.startswith('adl') else 11 if n.startswith('ro') else 1
    L=[f'=== mu-{n}']
    lost=[m for m in modes if m not in pub and M[n,m]=='same']; wrong=[m for m in modes if m not in pub and M[n,m]=='WRONG']
    if n in HELD and (lost or wrong):
        t='p' if 'const' in n or n.startswith('ro') else 'k'
        call='::legacy::p<int>(0)' if t=='p' else '::legacy::k('+('lib::A()) + ::legacy::k(3)' if 'adl' in n else '1)')
        L+=[f'# Right image, in each mode, with the policy line `stay legacy::{t}`:',f'# `acme::g` calls `{call}`.']
    elif lost: L+=['# Right image: the definition moves with its use.']
    if n not in HELD and any(M[n,m]=='WRONG' and O[n,m]=='same' for m in wrong): L+=['# With ladders main published a wrong one.']
    L+=[f'value {val}']+(['publishes '+' '.join(pub)] if pub else [])
    if lost: L.append('loss '+' '.join(lost)+': '+(BIND if 'old-only' in n or n=='body-nested' else SPLIT))
    if wrong: L.append('was_wrong '+' '.join(wrong))
    rest=[m for m in modes if m not in pub+lost+wrong]
    if rest: L.append('never '+' '.join(rest))
    for f,t in c.items(): L+=['--- '+f,t.rstrip()]
    out+=L
exec(open('$BUILD/622-scratch/r4/casesf14.py').read())
for k in ('const','body'):
    n=k+'-global-only'
    out+=[f'=== mu-{n}','# KNOWN WRONG in ordinary mode, on main too: the header declares it in the global','# namespace only, the definition moves, and the template that stays finds that one.','value 1','publishes judged ladders ordinary','wrong ordinary: none']
    for f,t in CASES[n]['files'].items(): out+=['--- '+f,t.rstrip()]
open(sys.argv[2],'w').write('\n'.join(out)+'\n')
