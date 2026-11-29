// std: c++20
#include "side.h"
namespace N {
template<int v> requires (v > 0) struct X;
template<class V> struct S {
#ifdef B
  template<int v> requires (v > 0) friend struct N::X;
#else
  template<int v> requires (v > 0) friend struct X;
#endif
};
S<int> s;
}
