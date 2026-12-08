// std: c++20
#include "side.h"
// WP-325, rule 11: read the destroyed type through a parameter's decltype.
// No default argument here, because of the default-argument placement bug:
// the tree builder also reads the converted parameter type of a default
// argument in that expression's node, for any written expression in the
// type. Follow-up DIGEST-DEFARG-TYPE fixes it and restores `= nullptr`.
template<int N> struct Q { using I = int; enum E { e1 }; };
template<int N> struct X { };
template<int N> struct Bk { };
int *p;
X<8> *q;
int f(int);
#ifdef B
long f(long);
#endif
template<class T> void g(T t, decltype(q->~X<sizeof(sizeof(f(t)))>()) *);
