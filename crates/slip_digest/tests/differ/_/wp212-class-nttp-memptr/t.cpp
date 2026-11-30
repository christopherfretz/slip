#include "side.h"
// WP-212: class-type NTTP holding a member function pointer: C::m<int> vs C::m(int).
struct C {
    template <class U> void m(U) {}
#ifdef B
    void m(int) {}
#endif
};
struct Box { void (C::*mp)(int); };
template <Box b> int ei() { return 0; }
template int ei<Box{&C::m}>();
