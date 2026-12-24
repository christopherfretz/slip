#include "pre.h"
int hit(...);
template <class T> struct W { using type = decltype(hit(T())); };
template <class T, class A = void> struct X { static constexpr int v = 7; };
template <class T> struct X<T, typename V<decltype(miss(T()) + sizeof(W<T>))>::type> { static constexpr int v = 9; };
constexpr int x = X<acme::E>::v;
VALUE
