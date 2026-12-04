// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
template <class T, class = void_t<typename T::X>> using GA3 = G3<T>;
#ifdef B
template <class T> explicit(sizeof(void_t<typename T::X> *) > 0) G3(T) -> G3<T>;
#endif
GA3 g{n::S{}};
