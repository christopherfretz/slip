// std: c++20
#include "head.h"
template <class T, class U = void_t<typename T::X>> using AD = int;
template <class T> using AE = AD<T>;
AE<n::S> v = 0;
