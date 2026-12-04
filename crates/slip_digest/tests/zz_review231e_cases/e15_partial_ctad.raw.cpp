// std: c++20
#include "head.h"
template <class T, class = void> struct PG { PG(T) {} };
template <class T> struct PG<T, void_t<typename T::X>> { PG(T) {} int m; };
template <class T> using PGA = PG<T>;
PGA g{n::S{}};
