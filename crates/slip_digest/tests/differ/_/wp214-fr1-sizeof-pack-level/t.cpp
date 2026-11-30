#include "side.h"
// WP-214 fix round 1 (review): sizeof... of the outer pack vs the inner one.
#ifdef B
template<class... Ts> struct O { template<class... Us> struct I { int x; I() : x(sizeof...(Us)) {} }; };
#else
template<class... Ts> struct O { template<class... Us> struct I { int x; I() : x(sizeof...(Ts)) {} }; };
#endif
