// std: c++20
#include "side.h"

template<class Aa, class Bb = Aa*> struct Yd;
namespace N {
constexpr int K = 2;
template<class U, decltype(K) p, Yd<int> *q> struct X;
template<class V> struct S {
  Yd<int> *m;
  decltype(K) n = 0;
#ifdef B
  template<class U, decltype(K) p, Yd<int> *q> friend struct N::X;
#else
  template<class U, decltype(K) p, Yd<int> *q> friend struct X;
#endif
};
S<int> s;
}
