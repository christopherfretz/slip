#include "side.h"
// WP-214 fix round 1 (review): an expression template argument of the mem-initializer-id's base, `Bb<T, g(1)>`, whose call side B binds to another overload of the same value: the canonical type is Bb<T, 1> on both sides; only the operand unit holds the call.
template<class T, int N> struct Bb { Bb(); Bb(int); };
constexpr int g(long) { return 1; }
#ifdef B
constexpr int g(int) { return 1; }
#endif
template<class T> struct S : Bb<T, 1> { S() : Bb<T, g(1)>(1) {} };
