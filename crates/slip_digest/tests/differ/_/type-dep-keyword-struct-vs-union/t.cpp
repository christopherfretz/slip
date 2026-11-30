#include "side.h"
// WP-106 item 2: struct against union in DependentName differs.
#ifdef B
template <class T> struct S { union T::x m; };
#else
template <class T> struct S { struct T::x m; };
#endif
