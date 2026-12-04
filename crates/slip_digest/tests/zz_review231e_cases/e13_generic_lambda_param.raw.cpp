// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
template <class T, class = void_t<typename T::X>> using GA3 = G3<T>;
auto l = [](auto u, decltype(GA3{u}) *p = nullptr) { return 0; };
int u = l(n::S{});
