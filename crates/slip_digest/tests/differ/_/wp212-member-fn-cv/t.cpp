#include "side.h"
// WP-212: pointer to member function cv-overload: C::m() vs C::m() const.
struct C {
    void m() {}
    void m() const {}
};
template <auto p> int ei() { return 0; }
#ifdef B
template int ei<static_cast<void (C::*)() const>(&C::m)>();
#else
template int ei<static_cast<void (C::*)()>(&C::m)>();
#endif
