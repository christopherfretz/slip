// std: c++20
#include "side.h"
// PR #61 FR1 (SF-1): valid-both-sides replacement for
// `indeterminate/_/wp126-fr3-qualified-concept-differs`: `requires C<U>` vs
// `requires D<U>` on a qualified friend class template (primary and friend
// changed together; both sides valid C++20).
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;
namespace N {
#ifdef B
template<class U> requires D<U> class X;
struct S {
  template<class U> requires D<U> friend class N::X;
};
#else
template<class U> requires C<U> class X;
struct S {
  template<class U> requires C<U> friend class N::X;
};
#endif
}
