// std: c++20
#include "side.h"
// WP-433 review probe: the befriending class template is in inline `N::I`.
// Side A's unqualified friend class template declares a new `N::I::X`
// ([namespace.memdef]/3: the inline namespace is the innermost enclosing
// namespace); side B befriends `N::X`.
namespace N {
template<class U> class X;
inline namespace I {
template<class V> struct S {
#ifdef B
  template<class U> friend class N::X;
#else
  template<class U> friend class X;
#endif
};
}
}
