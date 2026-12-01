#include "side.h"
// std: c++20
// re-check e probe: the lambda's body in the alias differs; f<char> is valid on both.
template <bool V, class T> struct A { static constexpr bool value = V; };
#ifdef B
template <class T> using AT = A<[] { return sizeof(T) <= sizeof(T *); }(), T>;
#else
template <class T> using AT = A<[] { return sizeof(T) != sizeof(T *); }(), T>;
#endif
template <class T> struct BB { using type = T; };
template <class T> int f() { return BB<AT<T>>::type::value ? 1 : 2; }
int use = f<char>();
