# may a dependent call be written with the full name of the function that stays? hand images; slip verify decides
import sys; sys.path.insert(0,str(__import__('pathlib').Path(__file__).resolve().parent)); import hand,pathlib
hand.W=pathlib.Path(__file__).resolve().parent/'wh'; hand.run.W=hand.W; hand.W.mkdir(exist_ok=True); hand.V=sys.argv[1]
DEP='#pragma once\nnamespace legacy {\nstruct Base { int v = 14; };\ntemplate <class T> int cf(const T &t) { return t.v; }\n}\n'
def go(n,item,call,main):
    H='#pragma once\n#include "../dep/dep.h"\nnamespace %s {\n'+item+'%s\n}\n'
    M='#include "op.h"\nint main() { '+main+' }\n'
    base={'dep/dep.h':DEP,'own/op.h':H%('legacy',call),'own/main.cpp':M%dict(n='legacy')}
    st=[]
    f=lambda c:{'dep/dep.h':DEP,'own/op.h':H.replace(': Base',': ::legacy::Base')%('acme',c),'own/main.cpp':M%dict(n='acme')}
    hand.verify(n+', call as written',base,f(call),st); hand.verify(n+', full name',base,f(call.replace('cf(','::legacy::cf(').replace('cf<','::legacy::cf<')),st)
own='struct Item { int v = 14; };\n'; der='struct Item : Base {};\n'
for n,it in (('argument class moves',own),('argument class moves, its base stays',der)):
    go('template, '+n,it,'template <class T> int use(T x) { return cf(x); }','return %(n)s::use(%(n)s::Item());')
    go('template-id, '+n,it,'template <class T> int use(T x) { return cf<T>(x); }','return %(n)s::use(%(n)s::Item());')
go('generic lambda',own,'inline int use() { return [](auto x) { return cf(x); }(Item()); }','return %(n)s::use();')
