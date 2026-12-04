// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
template <class T, class = void_t<typename T::X>> using GA3 = G3<T>;
template <class T> struct W2 { W2(T, void *) {} };
template <class T> W2(T, decltype(GA3{T{}}) *) -> W2<T>;
W2 w{n::S{}, nullptr};
