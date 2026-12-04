// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
template <class T, class = void_t<typename T::X>> using GA3 = G3<T>;
template <class T> using GA4 = GA3<T>;
template <class T> using GA5 = GA4<T>;
GA5 g{n::S{}};
