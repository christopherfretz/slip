#include "side.h"
// WP-212 equal control: same function reached via namespace vs namespace alias.
namespace n { void f(int) {} }
namespace m = n;
template <void (*p)(int)> int ei() { return 0; }
#ifdef B
template int ei<m::f>();
#else
template int ei<n::f>();
#endif
