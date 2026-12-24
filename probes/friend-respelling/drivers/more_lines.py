import forms as cases, friend_only as extra2, copy
from forms import N
C={}
c=copy.deepcopy(cases.C["legacy::acme exists"]); c["stay"]+=["legacy::acme::X"]; c["posts"].pop("friend class acme::M"); C["legacy::acme, X named as a stayer"]=c
Z=lambda ns: N(ns,"inline int z() { return 0; }")
def stay(k,l,st,call):
    c=copy.deepcopy(cases.C[k]); f=lambda x,ns:(x[0]+Z(ns),x[1].replace("; }\n",f" + {ns}::z(); }}\n"),x[2])
    c["pre"]=f(c["pre"],"legacy"); c["posts"]={l:f(c["posts"][l],"acme")}; c["stay"]+=[st]; C[k+", it stays"]=c
stay("class that only the friend declaration names","friend not respelled","legacy::M",0)
stay("friend defined in the class","definition stays, call as it was","legacy::f(legacy::S &)",0)
c=copy.deepcopy(extra2.C["O S<T> function of S<T> + lines"]); c["extra"]+="created acme::f(legacy::S<int> &)\n"; C["O S<T> function + 4 lines"]=c
c=copy.deepcopy(extra2.C["4 again"]); c["extra"]="changed legacy::f(legacy::S &)\n"; c["posts"].pop("the function not declared ahead"); C["4 + line"]=c
c=copy.deepcopy(extra2.C["O S<T> function of S<T>"]); T="template <class U> friend int (::acme::f)(S<U>&);"
C["O S<T> function template of S<U>"]=dict(pre=tuple(x.replace("friend int f(S<T>&);","template <class U> friend int f(S<U>&);") for x in c["pre"][:3])+({"m.h":c["pre"][3]["m.h"].replace("inline int f(S<int>&","template <class U> int f(S<U>&")},),
 posts={k:tuple(x.replace("friend int (::acme::f)(S<T>&);",T).replace("int f(::legacy::S<int>&);","template <class U> int f(::legacy::S<U>&);") for x in p[:3])+({"m.h":p[3]["m.h"].replace("inline int f(::legacy::S<int>&","template <class U> int f(::legacy::S<U>&")},) for k,p in c["posts"].items()},stay=c["stay"],std=17,dep=c["dep"],dep1=None)
