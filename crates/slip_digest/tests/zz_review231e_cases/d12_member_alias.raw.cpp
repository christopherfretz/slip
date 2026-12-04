// std: c++20
#include "head.h"
template <class Q> struct H { template <class T, class = void_t<typename T::X>> using AD = int; };
H<int>::AD<n::S> v = 0;
