#include "head.h"
#define MX(a) a
template <class Q> struct Host {
  template <class T, class Z, void *P> struct W {};
  template <class T, void_t<MX(typename T::X), MX(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
};
int u = Host<int>::W<n::S, int, nullptr>::v;
