// std: c++20
#include "side.h"
// Review probe: the templated stream is a generic lambda inside a non-template function.
template<int N> struct X {};
int f(int);
#ifdef B
long f(long);
#endif
void h(X<8> *q) { auto l = [q](auto t) { q->~X<sizeof(sizeof(f(t)))>(); }; (void)l; }
