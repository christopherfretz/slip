// std: c++20
#include "head.h"
template <class T> struct M { using type = void_t<typename T::X> *; };
template <class T, unsigned A = alignof(typename M<T>::type)> using AS = int;
AS<n::S> v = 0;
