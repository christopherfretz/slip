// std: c++20
#include "side.h"
// WP-126 FR3 (SF2): a type-constraint whose argument names the head's own
// parameter (`Same<U> W`), in `S<V>`, requalified. Written for the review's
// M3 (`refs.rs`'s depth), which no friend head reaches (`docs/wp/WP-126.md`).
template<class T, class U> concept Same = __is_same(T, U);
namespace N {
template<class U, Same<U> W> class X;
template<class V> struct S {
#ifdef B
  template<class U, Same<U> W> friend class N::X;
#else
  template<class U, Same<U> W> friend class X;
#endif
};
S<int> s;
}
