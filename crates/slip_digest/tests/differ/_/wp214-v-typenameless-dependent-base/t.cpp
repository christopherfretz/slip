#include "side.h"
// WP-214 variant: a dependent base named without `typename` (a mem-initializer-id is a type-only context, [temp.res.general]/4; P0634, C++20): T::Bb vs T::Bc.
#ifdef B
template<class T> struct S : T::Bb, T::Bc { S() : T::Bc(1) {} };
#else
template<class T> struct S : T::Bb, T::Bc { S() : T::Bb(1) {} };
#endif
