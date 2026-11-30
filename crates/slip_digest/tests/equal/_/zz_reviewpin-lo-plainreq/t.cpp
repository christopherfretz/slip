// std: c++20
#include "side.h"
// Review of PR #61: own_spelling left-out invariant variant (plainreq).
template<class X, bool Flag> concept CB = Flag;
struct O {
  template<class U> requires (sizeof(U) > 0) struct In;
  template<class W> struct S {
    template<class U> requires (sizeof(U) > 0) friend struct In;
  };
};
O::S<char> inst;
