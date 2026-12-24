"""Single-factor variants of the two refusals."""
from values import S, B0, MD
C={}
def add(n,pre,post,m0,m1,**k):
    t=lambda h,m:(h,'#include "s.h"\n'+m,B0)
    C[n]=dict(pre=t(pre,m0),posts={"right":t(post,m1)},stay=["legacy::S"],std=20,dep="namespace legacy { class S; }\n",dep1=None,**k)
A="namespace acme { class M; }\n"; L="namespace legacy { class M; }\n"
G="friend class M;"; H="friend class ::acme::M;"
mm=lambda n:f"int main() {{ legacy::S s; return {n}::M::get(s); }}\n"
def body(x,st): return "class M { public: static int get(%s& s) { return s.v; } %s };"%(st,x.replace("{S}",st))
for tag,l in (("friend first",""),("declared before",L)):
    for n,x in (("member of type S","{S} own;"),("base S",None),("member S*","{S}* p;"),("get() of S called",'int q({S}& s) { return s.get(); }')):
        if x is None: b=lambda st:"class M : public %s { public: static int get(%s& s) { return s.v; } };"%(st,st)
        else: b=lambda st,x=x: body(x,st)
        SS=lambda fr:S(fr,"int get() { return 1; }")
        add(f"V1 {n}, {tag}",l+SS(G)+"namespace legacy { "+b("S")+" }\n",A+SS(H)+"namespace acme { "+b("::legacy::S")+" }\n",mm("legacy"),mm("acme"))
T="template <class T> "
tb="template <class T> class M { public: static int get(%s& s) { return s.v; } };"
mt=lambda n:f"int main() {{ legacy::S s; return {n}::M<int>::get(s); }}\n"
g=T+"friend class M;"; h=T+"friend class ::acme::M;"
add("V2 template, friend first",S(g)+"namespace legacy { "+tb%"S"+" }\n","namespace acme { template <class T> class M; }\n"+S(h)+"namespace acme { "+tb%"::legacy::S"+" }\n",mt("legacy"),mt("acme"))
add("V2 template, friend first, nothing moves, declaration ahead added",S(g)+"namespace legacy { "+tb%"S"+" }\n","namespace legacy { template <class T> class M; }\n"+S(g)+"namespace legacy { "+tb%"S"+" }\n",mt("legacy"),mt("legacy"))
add("V2 template, no private access, declaration ahead added, no friend","namespace legacy { template <class T> class M { public: int a = 7; }; }\n","namespace legacy { template <class T> class M; }\nnamespace legacy { template <class T> class M { public: int a = 7; }; }\n","int main() { return legacy::M<int>().a; }\n","int main() { return legacy::M<int>().a; }\n")
add("V2 template, a second friend class later",S(g)+"namespace legacy { "+tb%"S"+" }\n",S(g)+"namespace legacy { template <class T> class M; "+tb%"S"+" }\n",mt("legacy"),mt("legacy"))
