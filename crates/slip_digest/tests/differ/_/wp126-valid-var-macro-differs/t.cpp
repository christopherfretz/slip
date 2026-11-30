// std: c++20
#include "side.h"
// PR #61 FR1 (SF-1): valid-both-sides replacement for
// `indeterminate/_/wp126-fr3-var-macro-differs`: friend class template head
// changed through a macro argument together with the primary template.
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;
#define FR(CC, Q) template<class U> requires CC<U> friend class Q
namespace N {
#ifdef B
template<class U> requires D<U> class X;
struct S {
  FR(D, N::X);
};
#else
template<class U> requires C<U> class X;
struct S {
  FR(C, N::X);
};
#endif
}
