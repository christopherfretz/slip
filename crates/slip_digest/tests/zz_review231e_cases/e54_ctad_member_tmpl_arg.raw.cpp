// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
template <class T, class = void_t<typename T::X>> using GA3 = G3<T>;
template <int> struct BB {};
template <class U> struct MT { BB<sizeof(GA3{U{}})> m; };
MT<n::S> mt;
