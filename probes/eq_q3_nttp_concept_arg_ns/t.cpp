// std: c++20
#include "side.h"

template<class T, int k> concept Eq1 = sizeof(T) == k;
namespace N {
template<int n, Eq1<n> W> struct X;
template<int... ns> requires (Eq1<int, ns> && ...) struct X2;
template<class V> struct S {
#ifdef B
  template<int n, Eq1<n> W> friend struct N::X;
  template<int... ns> requires (Eq1<int, ns> && ...) friend struct N::X2;
#else
  template<int n, Eq1<n> W> friend struct X;
  template<int... ns> requires (Eq1<int, ns> && ...) friend struct X2;
#endif
};
S<int> s;
}
