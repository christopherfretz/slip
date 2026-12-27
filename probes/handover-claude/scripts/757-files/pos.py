# self-test of the position rule on the measured table
import re,sys
src=open('$BUILD/757-scratch/count2.py').read(); 
exec('import json,sys,os,re,difflib,collections\n'+src[src.index('TOK='):src.index('VARS=set()')]); VARS={'var'}; CONC={'C'}
exec(open('$BUILD/757-scratch/sym/forms.txt').read())
want={'parameter: Info<X> &':0,'typename Info<X>::type':0,'alias to a type, AlT<X>':0,'Info<X>::value in enable_if':1,'Al<X>::value':1,'var<X>':1,'decltype(tfun(X()))':1,'decltype(ofun(X()))':1,'decltype(one(X()))':0,'decltype(tfun<X>(X()))':1,'decltype(Info<X>::fn(X()))':1,'sizeof(Info<X>)':0,'array bound':1,'type of a template parameter, = 0':1,'default template argument':0,'noexcept':0,'requires clause, concept':1,'requires clause, value':1,'constrained parameter C X':0,'body only':0}
for n,(t,u) in F.items():
    T=toks('namespace legacy { '+t%'detail::'+' }'); g=0
    for ns,a,b,ps,fn in sigs(T):
        g+=any(asw(T,a,b,j,i,fn) for q,term,j,i in names(T,a,b,ps) if q.startswith('detail'))
    print('ok ' if g==want[n] else 'over' if g else 'BAD',n,g,'measured',want[n])
