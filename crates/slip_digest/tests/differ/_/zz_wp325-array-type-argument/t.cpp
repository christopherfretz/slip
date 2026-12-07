// std: c++20
#include "side.h"
// Review probe: the expression is an array bound inside a type template argument of the destroyed type.
template<class U> struct Y {};
int f(int);
#ifdef B
long f(long);
#endif
template<class T> void g(T t, Y<int[8]> *q) { q->~Y<int[sizeof(sizeof(f(t)))]>(); }
