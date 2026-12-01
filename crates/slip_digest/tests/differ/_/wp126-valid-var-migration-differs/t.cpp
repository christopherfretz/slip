// std: c++20
#include "side.h"
// PR #61 FR1 (SF-1): valid-both-sides replacement for
// `indeterminate/_/wp126-fr3-var-migration-differs`: the new namespace's
// concept of the same definition in place of the old root's, with primary and
// friend changed together so both sides are valid C++20.
namespace old {
template<class T> concept C = sizeof(T) > 0;
}
namespace nu {
template<class T> concept C = sizeof(T) > 0;
}
namespace old {
#ifdef B
template<class U> requires nu::C<U> class X;
#else
template<class U> requires old::C<U> class X;
#endif
}
namespace nu {
struct S {
#ifdef B
  template<class U> requires nu::C<U> friend class ::old::X;
#else
  template<class U> requires old::C<U> friend class ::old::X;
#endif
};
}
