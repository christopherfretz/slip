#include "side.h"
// WP-212 W1: &f resolves to f<int> in A and to non-template f(int) in B.
template <class U> void f(U);
#ifdef B
void f(int);
#endif
template <void (*p)(int)> int ei() { return 0; }
template int ei<f>();
