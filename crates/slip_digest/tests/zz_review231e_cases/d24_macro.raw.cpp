// std: c++20
#include "head.h"
template <class T, class U = void_t<typename T::X>> using AD = int;
#define MK(A) A<n::S> v = 0;
MK(AD)
