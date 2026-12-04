// std: c++20
#include "head.h"
template <class... T> struct GP { GP(T...) {} };
template <class... T> requires ((sizeof(VT(typename T::X) *) > 0) && ...) using GPA = GP<T...>;
GPA g{n::S{}, n::S{}};
