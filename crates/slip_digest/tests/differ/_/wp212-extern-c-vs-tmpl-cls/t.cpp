#include "side.h"
// WP-212 (class template specialisation): extern "C" function vs function template spec.
template <class U> void f(U) {}
#ifdef B
extern "C" void f(int) {}
#endif
template <void (*p)(int)> struct S { static int k() { return 0; } };
void use(S<f>) {}
