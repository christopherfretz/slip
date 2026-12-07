// std: c++20
#include "side.h"
// Review probe: `decltype` of an instantiation-dependent call as a type template argument of the destroyed type.
template<class U> struct Y {};
int f(int);
#ifdef B
long f(long);
#endif
template<class T> void g(T t, Y<unsigned long> *q) { q->~Y<decltype(sizeof(f(t)))>(); }
