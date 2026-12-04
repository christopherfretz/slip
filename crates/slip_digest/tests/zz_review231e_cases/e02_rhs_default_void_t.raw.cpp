// std: c++20
#include "head.h"
template <class T, class D> struct G2 { G2(T) {} };
template <class T, class D = void_t<typename T::X>> using GD = G2<T, D>;
GD g{n::S{}};
