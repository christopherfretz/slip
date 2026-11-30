#include "side.h"
// WP-212: extern "C" function vs function template specialisation as NTTP.
template <class U> void f(U) {}
#ifdef B
extern "C" void f(int) {}
#endif
template <void (*p)(int)> int ei() { return 0; }
template int ei<f>();
