#include "side.h"
// WP-214: two members of an anonymous union, each an IndirectField: the Member reference tells them apart.
#ifdef B
template<class T> struct S { union { int u; long v; }; S() : v(1) {} };
#else
template<class T> struct S { union { int u; long v; }; S() : u(1) {} };
#endif
