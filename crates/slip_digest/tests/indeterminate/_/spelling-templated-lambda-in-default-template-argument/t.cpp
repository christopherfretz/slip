// std: c++20
#include "side.h"
// §4.4 "Spellings", rule 11, templated: a lambda in a default template argument of a function template; the stream is the function template's (`spelling/pseudo-destructor-qualifier`).
template<int N> struct Q { using I = int; enum E { e1 }; };
template<int N> struct X { };
int *p;
X<8> *q;
int f(int);
#ifdef B
long f(long);
#endif
template<class T, int N = [] { p->Q<sizeof(sizeof(f(T())))>::I::~I(); return 0; }()> void g();
