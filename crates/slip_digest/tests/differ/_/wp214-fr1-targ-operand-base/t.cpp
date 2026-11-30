#include "side.h"
// WP-214 fix round 1 control: the same written type as a base specifier.
template<class T, int N> struct Bb { Bb(); Bb(int); };
constexpr int g(long) { return 1; }
#ifdef B
constexpr int g(int) { return 1; }
#endif
template<class T> struct S : Bb<T, g(1)> { };
