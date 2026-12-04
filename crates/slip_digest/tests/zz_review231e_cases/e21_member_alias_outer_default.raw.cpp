// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
template <class Q> struct H { template <class T, class = void_t<typename Q::X>> using GA3 = G3<T>; };
H<n::S>::GA3 g{1};
