#include "side.h"
// WP-212: null pointer vs non-null function pointer as NTTP.
void f(int) {}
template <void (*p)(int)> int ei() { return 0; }
#ifdef B
template int ei<nullptr>();
#else
template int ei<f>();
#endif
