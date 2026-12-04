// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
template <class Q> struct H { template <class T> requires (sizeof(void_t<typename Q::X> *) > 0) using GA3 = G3<T>; };
H<n::S>::GA3 g{1};
