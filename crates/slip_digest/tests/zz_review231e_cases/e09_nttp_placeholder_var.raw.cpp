// std: c++20
#include "head.h"
template <class T> struct G3 { constexpr G3(T) {} T t; };
template <class T, class = void_t<typename T::X>> using GA3 = G3<T>;
template <GA3 V> constexpr int nv = 1;
int u = nv<G3<n::S>{n::S{}}>;
