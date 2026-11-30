#include "side.h"
// WP-212 (class template specialisation): pointer to overloaded member function C::m<int> vs C::m(int).
struct C {
    template <class U> void m(U) {}
#ifdef B
    void m(int) {}
#endif
};
template <void (C::*p)(int)> struct S { static int k() { return 0; } };
void use(S<&C::m>) {}
