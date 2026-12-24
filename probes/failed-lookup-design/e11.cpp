#include "pre.h"
template <class T, class A = void> struct X { static constexpr int v = 7; };
template <class T> struct X<T, typename V<decltype(hit(miss(T()), T()))>::type> { static constexpr int v = 9; };
constexpr int x = X<acme::E>::v;
VALUE
