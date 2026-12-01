#include "side.h"
// WP-214 fix round 1 (review): the base's template argument names legacy::X vs acme::X (a stayer left unqualified after a move).
namespace legacy { struct X {}; }
namespace acme { struct X {}; }
template<class T, class U> struct Bb { Bb(); Bb(int); };
#ifdef B
template<class T> struct S : Bb<T, legacy::X>, Bb<T, acme::X> { S() : Bb<T, acme::X>(1) {} };
#else
template<class T> struct S : Bb<T, legacy::X>, Bb<T, acme::X> { S() : Bb<T, legacy::X>(1) {} };
#endif
