# g5.py: g3.py's harness with programs in which the chain of a specialization and that of its template could differ
import g3,sys
from g3 import *
S,F1,D1,U1=FORM['cls'][0],FORM['cls'][1],FORM['cls'][2],FORM['cls'][3]
um='int main() { return '+U1+'; }\n'; rd=NO+'int other() { legacy::Text t; (void)t; return 0; }\n'
fD=FORM['fnspec'][2]; uf='int main() { return legacy::get(legacy::Text()); }\n'
def extra():
  # the friend function has a parameter of ANOTHER owned class than the befriending one
  O='class Text; class Arg { public: typedef Text T; };'
  mk=lambda e:'int main() { return '+e+'; }\n'
  C=' class Text { @ int s; public: Text() : s(7) {} };'
  dc='template <class V> int h(V);'; d='template <class V> int h(V) { return typename V::T().s; }'
  for q,hd in (('one',{}),('two',{'b.cpp':rd})):
    for w,D in (('dep',dc+' '+d),('late',d)):
      for f,fr in {'spec':'friend int h<>(Arg);','specx':'friend int h<Arg>(Arg);','tmpl':'template <class V> friend int h(V);','ref':'friend int k<>(const Arg &);','ptr':'friend int j<>(Arg *);'}.items():
        dep=D.replace('h(V)','k(const V &)') if f=='ref' else D.replace('h(V)','j(V *)') if f=='ptr' else D
        ah=dc.replace('h(V)','k(const V &)') if f=='ref' else dc.replace('h(V)','j(V *)') if f=='ptr' else dc
        c={'ref':'legacy::k(legacy::Arg())','ptr':'legacy::j((legacy::Arg *)0)'}.get(f,'legacy::h(legacy::Arg())')
        add('pa-'+f+'-'+w+'-'+q,ns(dep),('#include "dep/d.h"\n' if w=='dep' else '')+ns(O+' '+('' if w=='dep' else ah)+C.replace('@',fr)),{'m.cpp':B4+mk(c),**hd})
g3.build=(lambda b:(lambda:(b(),P.clear() if len(sys.argv)<7 else None,extra())))(g3.build)
if 1:
  g3.build(); OUT=g3.OUT='/dev/shm/w739/'+sys.argv[1]; bins=[b.split('=') for b in sys.argv[2].split(',')]; rx=sys.argv[5] if len(sys.argv)>5 else ''
  T=[(n,s,m,b) for n in P if re.search(rx,n) for s in sys.argv[4].split(',') for m in sys.argv[3].split(',') for b in bins]
  with ThreadPoolExecutor(8) as ex:
    for l in ex.map(one,T): print(l,flush=True)
