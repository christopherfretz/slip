#include "side.h"
// WP-214 fix round 1 (review): Bb<T> vs Bb<typename T::type> as the mem-initializer-id.
template<class T> struct Bb { Bb(); Bb(int); };
#ifdef B
template<class T> struct S : Bb<T>, Bb<typename T::type> { S() : Bb<typename T::type>(1) {} };
#else
template<class T> struct S : Bb<T>, Bb<typename T::type> { S() : Bb<T>(1) {} };
#endif
