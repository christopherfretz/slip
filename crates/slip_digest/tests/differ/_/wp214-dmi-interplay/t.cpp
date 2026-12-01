#include "side.h"
// WP-214: a member with a default member initialiser; side B gives it a mem-initializer with the same value, which replaces the default ([class.base.init]/10): the pattern's list differs (the instantiations' resolved lists too: a written initializer vs the default one).
#ifdef B
template<class T> struct S { int a = 5; S() : a(5) {} };
#else
template<class T> struct S { int a = 5; S() {} };
#endif
S<int> s;
