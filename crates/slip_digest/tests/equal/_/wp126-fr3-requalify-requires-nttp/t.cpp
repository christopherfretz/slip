// std: c++20
#include "side.h"
// WP-126 FR3 (MF1, probe r1): a requires-clause naming the head's own non-type parameter.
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
