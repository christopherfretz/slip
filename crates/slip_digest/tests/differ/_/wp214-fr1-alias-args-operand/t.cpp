#include "side.h"
// WP-214 fix round 1 (review N1, the mutant, operands::written_type): an alias specialisation as the mem-initializer-id whose second argument its target ignores: A<int, int> vs A<int, long> are both Bb<int>; only the operand unit (site 8) holds the written arguments.
template<class T> struct Bb { Bb(); Bb(int); };
template<class T, class U> using A = Bb<T>;
#ifdef B
template<class T> struct S : Bb<int> { S() : A<int, long>(1) {} };
#else
template<class T> struct S : Bb<int> { S() : A<int, int>(1) {} };
#endif
