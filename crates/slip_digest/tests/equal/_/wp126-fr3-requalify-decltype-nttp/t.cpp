// std: c++20
#include "side.h"
// WP-126 FR3 (MF1, probe r2): `decltype(n)` in a non-type parameter's type: the name
// inside the type is written by the type, not met, so both sides write it in the
// friend's operand unit.
namespace N {
template<int n, decltype(n)* p> struct X;
template<class V> struct S {
#ifdef B
  template<int n, decltype(n)* p> friend struct N::X;
#else
  template<int n, decltype(n)* p> friend struct X;
#endif
};
S<int> s;
}
