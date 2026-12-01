#include "side.h"
// WP-214: two mem-initializers of the pattern exchanged. The pattern's list is digested in written order: the order of initialisation is the class's declaration order ([class.base.init]/13), so the exchange changes no instantiation's behaviour, but it changes the written form (and -Wreorder); the pattern differs on the safe side. The instantiation's resolved list is in declaration order.
#ifdef B
template<class T> struct S { int a, b; S() : b(2), a(1) {} };
#else
template<class T> struct S { int a, b; S() : a(1), b(2) {} };
#endif
S<int> s;
