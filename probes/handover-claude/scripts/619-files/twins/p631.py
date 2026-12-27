import json
from twins import P as A; from twins2 import P as B2; from twins3 import P as C3
def rows(M): return [json.loads(l) for l in open(f'$BUILD/619-scratch/{M}.jsonl')]
wrong=lambda M:{r['name'] for r in rows(M) if any(r[c][0]!=r[c][1] for c in('clang++-19','g++-14'))}
acc=lambda M:{r['name'] for r in rows(M) if r['r']['verdict']=='verified'}
P={}
w=wrong('twins'); P.update({'template_'+n:q for n,q in A.items() if n in w})
w=wrong('twins2')&acc('twins2'); P.update({'plain_'+n:q for n,q in B2.items() if n in w and n.startswith(('adl_','own_'))}); P.update({n:q for n,q in B2.items() if n in w and not n.startswith(('adl_','own_'))})
P.update({n:C3[n] for n in('call_init','sat_init','ctor_init')})
