// std: c++20
#include "head.h"
template <class T, class U> struct G5 { G5(T, U) {} };
template <class T, class U> explicit(sizeof(typename T::X) > 0) G5(T, U) -> G5<T, U>;
template <class U> using GA5 = G5<n::S, U>;
GA5 g{n::S{}, 1};
