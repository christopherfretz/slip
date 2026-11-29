// std: c++20
#include "side.h"
template<class Aa, class Bb = Aa*> struct Yd;
namespace N {
constexpr int K = 2;
template<class U, decltype(K) p> struct X;
template<class V> struct S {
  decltype(K) n = 0;
#ifdef B
  template<class U, decltype(K) p> friend struct N::X;
#else
  template<class U, decltype(K) p> friend struct X;
#endif
};
S<int> s;
}
