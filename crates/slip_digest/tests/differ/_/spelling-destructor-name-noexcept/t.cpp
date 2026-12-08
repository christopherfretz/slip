// std: c++20
#include "side.h"
// WP-325, rule 11: read the destroyed type through a noexcept operand.
template<int N> struct Q { using I = int; enum E { e1 }; };
template<int N> struct X { };
template<int N> struct Bk { };
int *p;
X<8> *q;
int f(int);
#ifdef B
long f(long);
#endif
template<class T> void g(T t) noexcept(noexcept(q->~X<sizeof(sizeof(f(t)))>()));
