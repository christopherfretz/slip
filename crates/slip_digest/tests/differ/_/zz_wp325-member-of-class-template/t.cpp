// std: c++20
#include "side.h"
// Review probe: the destructor call sits in a member function of a class template, called with `.`.
template<int N> struct X {};
int f(int);
#ifdef B
long f(long);
#endif
template<class T> struct S { void h(T t, X<8> &r) { r.~X<sizeof(sizeof(f(t)))>(); } };
