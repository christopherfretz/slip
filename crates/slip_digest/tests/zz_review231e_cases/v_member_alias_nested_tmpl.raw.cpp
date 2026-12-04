// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
template <class Q> struct H { template <class R> struct I { template <class T, class = void_t<typename T::X>> using GA3 = G3<T>; }; };
H<int>::I<long>::GA3 g{n::S{}};
