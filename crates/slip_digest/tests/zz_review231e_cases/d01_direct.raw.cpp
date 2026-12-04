// std: c++20
#include "head.h"
template <class T, class U = void_t<typename T::X>> using AD = int;
AD<n::S> v = 0;
