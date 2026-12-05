#include "side.h"
// WP-214: the member a renamed b, with its mem-initializer: the pattern constructor's Member reference follows the member's key, which changes.
#ifdef B
template<class T> struct S { int b; S() : b(1) {} };
#else
template<class T> struct S { int a; S() : a(1) {} };
#endif
