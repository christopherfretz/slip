// std: c++20
#include "side.h"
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
