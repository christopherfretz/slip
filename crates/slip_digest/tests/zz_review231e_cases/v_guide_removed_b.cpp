// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
template <class T, class = VT(typename T::X)> using GA3 = G3<T>;
#ifndef B
template <class T, class = VT(typename T::X)> G3(T) -> G3<T>;
#endif
GA3 g{n::S{}};
