// std: c++20
#include "head.h"
template <class T, int N = sizeof(void_t<typename T::X> *)> using AN = int;
AN<n::S> v = 0;
