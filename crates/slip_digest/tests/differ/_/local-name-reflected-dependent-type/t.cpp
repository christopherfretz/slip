// std: c++26
#include "side.h"
// digest §4.3 "Names a program reads": a local type, dependent.
template <auto V> int q = 0;
template <class T> int f() {
#ifdef B
    struct Y { T t; };
    return q<^^Y>;
#else
    struct X { T t; };
    return q<^^X>;
#endif
}
