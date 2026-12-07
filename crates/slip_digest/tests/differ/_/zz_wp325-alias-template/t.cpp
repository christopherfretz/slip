// std: c++20
#include "side.h"
// Review probe: the destroyed type is an alias template specialization whose argument holds the call.
template<int N> struct X {};
template<int N> using A = X<8>;
int f(int);
#ifdef B
long f(long);
#endif
template<class T> void g(T t, X<8> *q) { q->~A<sizeof(sizeof(f(t)))>(); }
