#include "side.h"
// WP-212 (class template specialisation): class-type NTTP holding member function pointer.
struct C {
    template <class U> void m(U) {}
#ifdef B
    void m(int) {}
#endif
};
struct Box { void (C::*mp)(int); };
template <Box b> struct S { static int k() { return 0; } };
void use(S<Box{&C::m}>) {}
