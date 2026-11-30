#include "side.h"
// WP-212 (class template specialisation): function reference NTTP f<int> vs f(int).
template <class U> void f(U) {}
#ifdef B
void f(int) {}
#endif
template <void (&p)(int)> struct S { static int k() { return 0; } };
void use(S<f>) {}
