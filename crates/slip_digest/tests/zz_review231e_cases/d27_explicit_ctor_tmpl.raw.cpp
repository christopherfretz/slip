// std: c++20
#include "head.h"
template <class T, class U = void_t<typename T::X>> using AD = int;
struct W { template <class T> explicit(sizeof(AD<T>) > 0) W(T) {} };
W w{n::S{}};
