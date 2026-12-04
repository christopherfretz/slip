// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
struct H { template <class T> requires (sizeof(void_t<typename T::X> *) > 0) using GA3 = G3<T>; };
H::GA3 g{n::S{}};
