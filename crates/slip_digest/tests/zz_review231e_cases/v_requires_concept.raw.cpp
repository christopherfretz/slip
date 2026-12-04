// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
template <class T> concept HX = sizeof(void_t<typename T::X> *) > 0;
template <class T> requires HX<T> using GA3 = G3<T>;
GA3 g{n::S{}};
