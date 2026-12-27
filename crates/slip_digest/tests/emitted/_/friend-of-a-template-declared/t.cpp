#include "side.h"
// WP-609: the friend of a class template only declares the function template.
// Its definition is the one of the namespace, which both images can use.
template <class T> struct Set {
    template <class U> friend int hook(U);
};
template <class U> int hook(U) { return 1; }
#ifndef B
Set<int> s;
int use() { return hook(0); }
#endif
