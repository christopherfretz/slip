#include "side.h"
// WP-212: pointer to overloaded member function: C::m<int> in A vs C::m(int) in B.
struct C {
    template <class U> void m(U) {}
#ifdef B
    void m(int) {}
#endif
};
template <void (C::*p)(int)> int ei() { return 0; }
template int ei<&C::m>();
