// std: c++20
#include "side.h"
// WP-433 review probe: the befriending class template is in `N::M`. Side A's
// unqualified friend class template declares a new `N::M::X`; side B
// befriends `N::X`.
namespace N {
template<class U> class X;
namespace M {
template<class V> struct S {
#ifdef B
  template<class U> friend class N::X;
#else
  template<class U> friend class X;
#endif
};
}
}
