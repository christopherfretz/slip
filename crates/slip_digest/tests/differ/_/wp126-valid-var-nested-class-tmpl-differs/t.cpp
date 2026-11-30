// std: c++20
#include "side.h"
// PR #61 FR1 (SF-1): valid-both-sides replacement for
// `indeterminate/_/wp126-fr3-var-nested-class-tmpl-differs`: `requires C<U>`
// vs `requires D<U>` in an instantiated nested class template `O<int>::S<long>`.
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;
namespace N {
#ifdef B
template<class U> requires D<U> class X;
#else
template<class U> requires C<U> class X;
#endif
template<class V> struct O {
  template<class W> struct S {
#ifdef B
    template<class U> requires D<U> friend class N::X;
#else
    template<class U> requires C<U> friend class N::X;
#endif
  };
};
O<int>::S<long> s;
}
