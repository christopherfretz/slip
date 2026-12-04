// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
G3(n::S) -> G3<n::S>;
template <class T, class = void_t<typename T::X>> using GA3 = G3<T>;
GA3 ga{n::S{}};
