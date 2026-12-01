#include "side.h"
// WP-214 fix round 1 control: the same alias specialisation as a base specifier.
template<class T> struct Bb { Bb(); Bb(int); };
template<class T, class U> using A = Bb<T>;
#ifdef B
template<class T> struct S : A<int, long> { };
#else
template<class T> struct S : A<int, int> { };
#endif
