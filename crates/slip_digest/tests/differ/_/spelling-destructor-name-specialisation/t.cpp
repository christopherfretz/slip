#include "side.h"
// WP-325, rule 11: read the destroyed type through a destructor template-id in a function body.
template<int N> struct X {};
int f(int);
#ifdef B
long f(long);
#endif
template<class T> void g(T t, X<8> *q) { q->~X<sizeof(sizeof(f(t)))>(); }
