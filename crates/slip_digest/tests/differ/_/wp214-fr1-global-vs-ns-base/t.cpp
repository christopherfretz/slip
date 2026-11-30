#include "side.h"
// WP-214 fix round 1 (review): ::Bx<T> vs N::Bx<T> as the mem-initializer-id.
template<class T> struct Bx { Bx(); Bx(int); };
namespace N { template<class T> struct Bx { Bx(); Bx(int); }; }
#ifdef B
template<class T> struct S : ::Bx<T>, N::Bx<T> { S() : N::Bx<T>(1) {} };
#else
template<class T> struct S : ::Bx<T>, N::Bx<T> { S() : ::Bx<T>(1) {} };
#endif
