// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
template <class T, int N = sizeof(void_t<typename T::X> *)> using GA3 = G3<T>;
GA3 ga{n::S{}};
