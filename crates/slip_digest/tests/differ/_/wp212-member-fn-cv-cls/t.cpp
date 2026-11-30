#include "side.h"
// WP-212 (class template specialisation): member function cv-overload C::m() vs C::m() const.
struct C {
    void m() {}
    void m() const {}
};
template <auto p> struct S { static int k() { return 0; } };
#ifdef B
void use(S<static_cast<void (C::*)() const>(&C::m)>) {}
#else
void use(S<static_cast<void (C::*)()>(&C::m)>) {}
#endif
