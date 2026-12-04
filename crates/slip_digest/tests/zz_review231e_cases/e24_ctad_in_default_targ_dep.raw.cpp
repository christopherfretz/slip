// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
template <class T, class = void_t<typename T::X>> using GA3 = G3<T>;
template <class U, class V = decltype(GA3{U{}})> struct WD {};
WD<n::S> wd;
