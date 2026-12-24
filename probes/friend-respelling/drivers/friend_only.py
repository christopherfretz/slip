"""Files that see only the friend declaration (b.cpp includes s.h, the mover is defined in m.h); and extra lines for refused images."""
import values, using_left as extra
from values import S, TS, MD
C={}
def split(n,fwd,g,h,d,use,tm=False,std=17,lines=None,ref=True):
    st="S" ; q="::legacy::S"; mk=TS if tm else S
    dep="namespace legacy { template <class T> class S; }\n" if tm else "namespace legacy { class S; }\n"
    ob="legacy::S<int> s;" if tm else "legacy::S s;"
    im=lambda ns,a,fr,x:(a+mk(fr),f'#include "m.h"\nint main() {{ {ob} return {ns}::{use}; }}\n','#include "s.h"\nint other() { return 0; }\n',{"m.h":f'#pragma once\n#include "s.h"\nnamespace {ns} {{ {d.replace("{S}",x)} }}\n'})
    base=dict(pre=im("legacy","",g,st),posts={"declaration ahead (right)":im("acme",f"namespace acme {{ {fwd.replace('{S}',q)} }}\n",h,q)},stay=["legacy::S"],std=std,dep=dep,dep1=None)
    C[n]=base
    if lines: C[n+" + lines"]=dict(base,extra="".join(l+"\n" for l in lines))
T="template <class T> "; U="template <class U> "
split("O class","class M;","friend class M;","friend class ::acme::M;",MD%"{S}","M::get(s)",lines=["changed legacy::M"])
split("O function","int f({S}&);","friend int f(S&);","friend int (::acme::f)(S&);","inline int f({S}& s) { return s.v; }","f(s)",lines=["changed legacy::f(legacy::S &)"])
split("O class template",T+"class M;",T+"friend class M;",T+"friend class ::acme::M;",T+"class M { public: static int get({S}& s) { return s.v; } };","M<int>::get(s)",lines=["changed legacy::M","changed legacy::M<int>"])
split("O function template",T+"int f({S}&, T);",T+"friend int f(S&, T);",T+"friend int (::acme::f)(S&, T);",T+"int f({S}& s, T) { return s.v; }","f(s, 1)",lines=["changed template <class> int legacy::f(legacy::S &, type-parameter-0-0)","changed legacy::f<int>(legacy::S &, int)"])
split("O S<T> class","class M;","friend class M;","friend class ::acme::M;","class M { public: static int get({S}<int>& s) { return s.v; } };","M::get(s)",tm=True,lines=["changed legacy::M"])
split("O S<T> function of S<T>","int f({S}<int>&);","friend int f(S<T>&);","friend int (::acme::f)(S<T>&);","inline int f({S}<int>& s) { return s.v; }","f(s)",tm=True,lines=["changed legacy::S","removed legacy::S::<friend legacy::f(legacy::S<type-parameter-0-0> &)>","created legacy::S::<friend acme::f(legacy::S<type-parameter-0-0> &)>"])
c=dict(values.C["3d a friend defined in the class moves out"]); c["posts"]={k:v for k,v in c["posts"].items() if "right" in k}; c["extra"]="changed legacy::f(const legacy::S &)\n"; C["3d + lines"]=c
for k,c in extra.C.items():
    if '+' in k: continue
    n='operator==' if 'X3c' in k else 'f'; a='(const legacy::S &, const legacy::S &)' if 'X3c' in k else '(const legacy::S &)'
    C[k+" + lines"]=dict(c,extra=f"placed legacy::<using ::acme::{n}>\nplaced legacy::<shadow acme::{n}{a}>\n")
C["4 again"]=values.C["4 a template of the same name, friend is a function"]
C["5b friend f<>(S<T>&)"]=dict(values.C["7 S<T>, friend is a function, a template has its name"])
import copy
c=copy.deepcopy(C["5b friend f<>(S<T>&)"]); 
c["pre"]=tuple(x.replace("friend int f(S<T>&)","friend int f<>(S<T>&)") for x in c["pre"]); p=c["posts"].pop("respelled")
c["posts"]={"respelled f<>":tuple(x.replace("(::acme::f)","(::acme::f<>)") for x in p),"respelled without <>":p}; C["5b friend f<>(S<T>&)"]=c
