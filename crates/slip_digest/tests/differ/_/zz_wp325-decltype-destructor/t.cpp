// std: c++20
#include "side.h"
// Review probe: a destructor named through `~decltype(e)` whose operand holds an instantiation-dependent call.
template<int N> struct X {};
template<int N> X<8> mk();
int f(int);
#ifdef B
long f(long);
#endif
template<class T> void g(T t, X<8> *q) { q->~decltype(mk<sizeof(sizeof(f(t)))>())(); }
