#include "side.h"
// WP-214 fix round 1 (review): an alias template as the mem-initializer-id, its target B<T> vs B<T*>.
template<class T> struct Bb { Bb(); Bb(int); };
template<class T> using A1 = Bb<T>;
template<class T> using A2 = Bb<T *>;
#ifdef B
template<class T> struct S : Bb<T>, Bb<T *> { S() : A2<T>(1) {} };
#else
template<class T> struct S : Bb<T>, Bb<T *> { S() : A1<T>(1) {} };
#endif
