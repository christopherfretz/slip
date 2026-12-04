// std: c++20
#include "head.h"
template <class T, class = void> struct PG { PG(T) {} static constexpr int v = 1; };
template <class T> struct PG<T, void_t<typename T::X>> { PG(T) {} static constexpr int v = 2; };
template <class T> using PGA = PG<T>;
int u = decltype(PGA{n::S{}})::v;
