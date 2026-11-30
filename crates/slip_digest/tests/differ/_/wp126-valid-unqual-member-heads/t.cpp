// std: c++20
#include "side.h"
// PR #61 FR1 (SF-1): valid-both-sides replacement for the 5
// `indeterminate/_/wp126-friend-unqual-member-*` pairs (param kind, param
// count, pack vs non-pack, requires-clause, and in-template enclosing class).
template<class T> concept C = sizeof(T) == 4;
struct O {
#ifdef B
  template<int U> struct InKind;
  template<class U, class V> struct InCount;
  template<class U> struct InPack;
  template<class U> requires C<U> struct InReq;
#else
  template<class U> struct InKind;
  template<class U> struct InCount;
  template<class... U> struct InPack;
  template<class U> struct InReq;
#endif
  struct S {
#ifdef B
    template<int U> friend struct InKind;
    template<class U, class V> friend struct InCount;
    template<class U> friend struct InPack;
    template<class U> requires C<U> friend struct InReq;
#else
    template<class U> friend struct InKind;
    template<class U> friend struct InCount;
    template<class... U> friend struct InPack;
    template<class U> friend struct InReq;
#endif
  };
};
template<class T> struct OT {
#ifdef B
  template<int U> struct In;
#else
  template<class U> struct In;
#endif
  struct S {
#ifdef B
    template<int U> friend struct In;
#else
    template<class U> friend struct In;
#endif
  };
};
OT<int>::S ots;
