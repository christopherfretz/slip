// std: c++20
#include "side.h"
// PR #61 FR1 (SF-1): valid-both-sides replacement for
// `indeterminate/_/wp126-friend-class-template-head`, `-requires`,
// `-requires-inst`, and `-member-class-template-head-inst`.
template<class T> concept C = sizeof(T) > 0;
namespace N {
#ifdef B
template<int U> class X;
template<class U> requires C<U> class XR;
#else
template<class U> class X;
template<class U> class XR;
#endif
}
struct O {
#ifdef B
  template<int U> struct In;
#else
  template<class U> struct In;
#endif
};
struct S {
#ifdef B
  template<int U> friend class N::X;
  template<class U> requires C<U> friend class N::XR;
#else
  template<class U> friend class N::X;
  template<class U> friend class N::XR;
#endif
};
template<class T> struct SI {
#ifdef B
  template<class U> requires C<U> friend class N::XR;
  template<int U> friend struct O::In;
#else
  template<class U> friend class N::XR;
  template<class U> friend struct O::In;
#endif
};
SI<int> si;
