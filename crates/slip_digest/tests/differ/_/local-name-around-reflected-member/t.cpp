// std: c++26
#include "side.h"
// digest §4.3 "Names a program reads": the local type around a member.
template <auto V> int q = 0;
int f() {
#ifdef B
    struct Y { void m() {} };
    return q<^^Y::m>;
#else
    struct X { void m() {} };
    return q<^^X::m>;
#endif
}
