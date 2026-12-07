// std: c++20
#include "side.h"
// Review probe: the expression sits in the destructor's nested-name-specifier, not in the destroyed type.
template<int N> struct X {};
template<int N> struct Q { using A = X<8>; };
int f(int);
#ifdef B
long f(long);
#endif
template<class T> void g(T t, X<8> *q) { q->Q<sizeof(sizeof(f(t)))>::A::~A(); }
