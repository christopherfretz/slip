#include "side.h"
// WP-212: recursive/nested NTTP: ei<&Holder<f>::g> with f<int> vs f(int).
template <class U> void f(U) {}
#ifdef B
void f(int) {}
#endif
template <void (*p)(int)> struct Holder { static void g(int) {} };
template <void (*q)(int)> int ei() { return 0; }
template int ei<&Holder<f>::g>();
