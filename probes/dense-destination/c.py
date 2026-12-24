# C: the call is in a template that stays or moves; only an instantiation shows it. acme part read-only, legacy part owned.
P={}
def add(n,d,o,m,**k):
    for t,i in(('','#include "dep/d.h"\n#include "own.h"\n'),(', read after','#include "own.h"\n#include "dep/d.h"\n')):
        P[n+t]=dict(files={'dep/d.h':'#pragma once\nnamespace acme {\n'+d+'\n}\n','own.h':'#pragma once\n'+o,'m.cpp':i+m},**k)
E='enum E { A };\n'
K={'c1 T * against T':('template <class T> constexpr int to_u(T *) { return 50; }','template <class T> constexpr int to_u(T) { return 7; }','to_u(v)'),
   'c2 const void * against ...':('inline int to_u(const void *) { return 50; }','inline int to_u(...) { return 7; }','to_u(v)'),
   'c3 T & against const T &':('template <class T> constexpr int to_u(T &) { return 50; }','template <class T> constexpr int to_u(const T &) { return 7; }','to_u(v)')}
for n,(d,l,c) in K.items():
    use='template <class T> int use(T v) { return '+c+'; }\n'; now='inline int now() { return use((legacy::E *)nullptr); }\n'; ns=lambda s:'namespace legacy {\n'+s+'}\n'
    add(n,d,ns(E+l+'\n')+use+now,'int main() { return now(); }\n')
    add(n+', use moves too',d,ns(E+l+'\n'+use+now),'int main() { return legacy::now(); }\n')
    add(n+', control other name',d.replace('to_u','to_v'),ns(E+l+'\n')+use+now,'int main() { return now(); }\n')
    add(n+', not instantiated',d,ns(E+l+'\n')+use,'int main() { return 7; }\n')
    add(n+', not instantiated, use moves too',d,ns(E+l+'\n'+use),'int main() { return 7; }\n')
