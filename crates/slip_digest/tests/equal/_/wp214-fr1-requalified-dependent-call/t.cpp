#include "side.h"
// WP-214 fix round 1 (review): a qualified dependent call in a pattern mem-initializer requalified from the global namespace (the migration's stayer).
namespace legacy { int f(long); }
#ifdef B
template<class T> struct S { int a; S() : a(::legacy::f(T())) {} };
#else
template<class T> struct S { int a; S() : a(legacy::f(T())) {} };
#endif
