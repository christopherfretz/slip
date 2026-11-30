#include "side.h"
// WP-214 fix round 1 (review): T::template Bp<int> vs T::template Bq<int> as the mem-initializer-id.
#ifdef B
template<class T> struct S : T::template Bp<int>, T::template Bq<int> { S() : T::template Bq<int>(1) {} };
#else
template<class T> struct S : T::template Bp<int>, T::template Bq<int> { S() : T::template Bp<int>(1) {} };
#endif
