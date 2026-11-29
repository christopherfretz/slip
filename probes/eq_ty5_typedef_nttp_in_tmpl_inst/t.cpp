// std: c++20
#include "side.h"
namespace N {
constexpr int K = 2;
using Sz = unsigned long;
template<class U, Sz n> struct X;
template<class V> struct S {
#ifdef B
  template<class U, Sz n> friend struct N::X;
#else
  template<class U, Sz n> friend struct X;
#endif
};
S<int> s;
}
