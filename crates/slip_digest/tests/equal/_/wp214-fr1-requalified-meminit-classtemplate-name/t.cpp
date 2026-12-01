#include "side.h"
// WP-214 fix round 1 (review SF1): the injected-class-name of a class template base (`Bb(1)`, ident) vs `Bb<int>(1)`, a non-dependent base.
namespace legacy { template<class U> struct Bb { Bb(int); };
#ifdef B
template <class T> struct Mine : Bb<int> { Mine() : Bb<int>(1) {} };
#else
template <class T> struct Mine : Bb<int> { Mine() : Bb(1) {} };
#endif
}
