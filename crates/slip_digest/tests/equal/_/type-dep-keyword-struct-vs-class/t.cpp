#include "side.h"
// WP-106 item 2: struct and class in DependentName canonicalise alike (as Struct).
#ifdef B
template <class T> struct S { class T::x m; };
#else
template <class T> struct S { struct T::x m; };
#endif
