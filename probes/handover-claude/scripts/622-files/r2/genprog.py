# writes tests/migrate_run/wp622_programs/*.txt from cases622.py and the f2a matrix
import json,importlib.util,os,collections,sys
H='$NOTES/622-files/'
s=importlib.util.spec_from_file_location('c',H+'cases622.py'); m=importlib.util.module_from_spec(s); s.loader.exec_module(m)
R=collections.defaultdict(dict)
for t in('f2a','f2x'):
    for l in open(f'$BUILD/622-scratch/{t}.jsonl'):
        d=json.loads(l); R[d['case'],d['mode']][d['std']]=d
G={'dependency':'ch cu ck cs cb ac ad','declared-forms':'ro ref var','owned':'own mac zz571 tie rev','destination':'rd jo','defaults':'df def','default-use':'dfu','block-scope':'bx','found':'fd','other':'rq rqt n38 wp406'}
J='the definition would join a declaration in the destination'
LOSS={'ch-inline-both':'the entity stays, and a macro of the dependency names it in a function that moves','mac-plain':'one macro opens the namespace of the declaration by name and of the definition by an argument',
 **{k:J for k in('rd-plain','rd-plain-both','jo-plain','jo-plain-both','df-ro-dest-nodef','df-ro-dest-mover-nodef')}}
SKIP={'ch-constexpr-pick','ch-plain','cu-c-target-legacy','cs-m-plain'} # the same as ref-*
num=lambda v:v if isinstance(v,int) else 'none'
out=collections.defaultdict(list); diff=[]
for k,c in m.C.items():
    if k in SKIP: continue
    g=[a for a,b in G.items() if k.split('-')[0] in b.split()]; assert len(g)==1,(k,g)
    h=[f'=== {k}']; pub=[]; wrong=None; fe=[]
    for md in('judged','ladders','ordinary'):
        r=R[k,md]; st={x:(d['state'],d['before'],d['after']) for x,d in r.items()}
        a=r['23']
        if len({(d['state'],num(d['before']['clang19']),num(d['before']['gcc14'])) for d in r.values()})>1: diff.append((k,md,{x:(d['state'],num(d['before']['clang19']),num(d['before']['gcc14'])) for x,d in r.items()}))
        if a['exit']: assert a['stop']=='fold_error' and a['exit']==1; fe.append(md)
        if a['after'] is not None:
            pub.append(md)
            assert num(a['after']['clang19'])==a['before']['clang19'],k
            if num(a['after']['gcc14'])!=num(a['before']['gcc14']): wrong=num(a['after']['gcc14'])
    b=a['before']; h.append(f"value {b['clang19']}")
    if num(b['gcc14'])!=b['clang19']: h.append(f"gcc {num(b['gcc14'])}")
    h.append(' '.join(['publishes']+pub))
    if fe: h.append(' '.join(['fold_error']+fe))
    if k in LOSS: assert 'judged' not in pub; h.append(f'loss judged: {LOSS[k]}')
    if wrong is not None: h.append(f'wrong {wrong}')
    h+= [l for l in c.get('policy','').splitlines() if l.startswith('stay')]
    f=dict(c['files'])
    if 'm.cpp' not in f: f['m.cpp']=f.pop('a.cpp')
    out[g[0]].append('\n'.join(h)+'\n'+''.join(f'--- {n}\n{t if t.endswith(chr(10)) else t+chr(10)}' for n,t in f.items()))
D='$BUILD/wt/622/crates/slip_cli/tests/migrate_run/wp622_programs'; os.makedirs(D,exist_ok=True)
for g,L in out.items(): open(f'{D}/{g}.txt','w').write(''.join(L)); print(g,len(L))
print('differ by standard:',diff)
