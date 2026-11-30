#include "side.h"
// WP-212 W1 (class template specialisation): f<int> in A vs non-template f(int) in B.
template <class U> void f(U) {}
#ifdef B
void f(int) {}
#endif
template <void (*p)(int)> struct S { static int k() { return 0; } };
void use(S<f>) {}
