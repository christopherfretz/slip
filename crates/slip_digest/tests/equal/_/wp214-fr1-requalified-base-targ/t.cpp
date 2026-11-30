#include "side.h"
// WP-214 fix round 1 (review): the base and its template argument requalified from the global namespace.
namespace legacy { struct X {}; template<class T, class U> struct Bb { Bb(); Bb(int); }; }
#ifdef B
template<class T> struct S : ::legacy::Bb<T, ::legacy::X> { S() : ::legacy::Bb<T, ::legacy::X>(1) {} };
#else
template<class T> struct S : legacy::Bb<T, legacy::X> { S() : legacy::Bb<T, legacy::X>(1) {} };
#endif
