#include "side.h"
// WP-214 fix round 1 (review): an explicit specialization of a constructor template of a plain class.
struct S { int x; template<class U> S(U); };
#ifdef B
template<> S::S(int) : x(2) {}
#else
template<> S::S(int) : x(1) {}
#endif
