#include "side.h"
// WP-212 (class template specialisation): auto NTTP with return-type-differing function templates.
#ifdef B
template <class U> int f(U) { return 0; }
#else
template <class U> void f(U) {}
#endif
template <auto p> struct S { static int k() { return 0; } };
#ifdef B
void use(S<static_cast<int (*)(int)>(&f<int>)>) {}
#else
void use(S<static_cast<void (*)(int)>(&f<int>)>) {}
#endif
