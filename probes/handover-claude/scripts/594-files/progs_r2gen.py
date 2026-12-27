"""One macro with an opening beside text at file scope: every opening kind x text kind x spelled or argument root x order."""
import itertools
P={}
H='#pragma once\nnamespace legacy { struct A { int x; }; int f(); template <class T> int t(T) { return 2; } struct S { int v; int m(); static int c; }; template <class T> struct J { static T x; }; template <class T> T J<T>::x = 6; }\n'
O={'empty':'namespace %s { }','decl':'namespace %s { int g(); }','def':'namespace %s { int k() { return 1; } }'}
Q={'f':'int %s::f() { return 3; }','m':'int %s::S::m() { return v; }','c':'int %s::S::c = 4;','et':'template int %s::t<int>(int);','ej':'template int %s::J<int>::x;','sp':'template <> int %s::t<char>(char) { return 7; }','spj':'template <> int %s::J<char>::x = 7;' }
Q['spj']='template <> char %s::J<char>::x = 7;'
REST={'f':'int legacy::f() { return 3; }\n','m':'int legacy::S::m() { return v; }\n','c':'int legacy::S::c = 4;\n'}
USE='int main() { legacy::S s{5}; return legacy::f() + s.m() - legacy::S::c + legacy::t(1L) - 6; }\n'
for (o,ot),r1,(q,qt),r2,order in itertools.product(O.items(),('legacy','N'),Q.items(),('legacy','N'),(0,1)):
    parts=[ot%r1,qt%r2]
    if order: parts.reverse()
    arg='N' in (r1,r2)
    P[f'{o}-{r1[0]}-{q}-{r2[0]}-{order}']={'h.h':H,'m.cpp':'#include "h.h"\n#define B'+('(N)' if arg else '')+' '+' '.join(parts)+'\nB'+('(legacy)' if arg else '')+'\n'+USE,'c.cpp':'#include "h.h"\n'+''.join(v for k,v in REST.items() if k!=q)}
# the same text in a macro with no opening beside it
for q,qt in Q.items():
    P[f'none-N-{q}']={'h.h':H,'m.cpp':'#include "h.h"\n#define B(N) '+qt%'N'+'\nB(legacy)\n'+USE,'c.cpp':'#include "h.h"\n'+''.join(v for k,v in REST.items() if k!=q)}
