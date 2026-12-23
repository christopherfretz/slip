#include "side.h"
// WP-609: the ordinary hidden friend: nothing outside the class declares
// it, so nothing can call it where the class is not instantiated.
template <class T> struct Set {
    friend int hidden(Set) { return 1; }
    template <class U> friend int hidden(Set, U) { return 2; }
};
#ifndef B
int use() { return hidden(Set<int>()) + hidden(Set<int>(), 0); }
#endif
