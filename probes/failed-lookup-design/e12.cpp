#include "pre.h"
int hit(...);
template <class R, class = void> struct Yb { };
template <class R> struct Yb<R, typename V<decltype(hit(R()))>::type> { };
template <class R> struct W2 : Yb<R> { using type = void; };
template <class T, class A = void> struct X { static constexpr int v = 7; };
template <class T> struct X<T, typename W2<decltype(miss(T()))>::type> { static constexpr int v = 9; };
constexpr int x = X<acme::E>::v;
VALUE
