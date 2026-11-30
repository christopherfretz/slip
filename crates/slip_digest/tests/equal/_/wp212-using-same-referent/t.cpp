#include "side.h"
// WP-212 equal control: same function reached via qualified name vs using-declaration.
namespace n { void f(int) {} }
using n::f;
template <void (*p)(int)> int ei() { return 0; }
#ifdef B
template int ei<f>();
#else
template int ei<n::f>();
#endif
