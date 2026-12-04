// std: c++20
#include "head.h"
template <class T, class U = void_t<typename T::X>> using AD = int;
template <class T, class V = AD<T>> struct WD {};
WD<n::S> w;
