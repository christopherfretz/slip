#include "../head.h"
template <class Q> struct Host {
  template <class T, class = void> struct PS { static constexpr int v = 0; };
  template <class T> struct PS<T, void_t<typename T::Nope>> { static constexpr int v = 0; };
};
int u = Host<int>::PS<n::S>::v;
