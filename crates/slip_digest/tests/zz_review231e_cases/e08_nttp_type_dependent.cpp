// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
template <class T, class = VT(typename T::X)> using GA3 = G3<T>;
template <class U> struct O { template <decltype(GA3{U{}}) *P> struct I {}; };
O<n::S>::I<nullptr> i;
