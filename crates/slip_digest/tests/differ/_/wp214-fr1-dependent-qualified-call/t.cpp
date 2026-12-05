#include "side.h"
// WP-214 fix round 1 (review): a qualified dependent call in a pattern mem-initializer; side B adds legacy::f(int), so S<int> calls it.
namespace legacy { int f(long); }
#ifdef B
namespace legacy { int f(int); }
#endif
template<class T> struct S { int a; S() : a(legacy::f(T())) {} };
