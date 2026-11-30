// std: c++20
#include "side.h"
// Review of PR #61 (WP-3710): a dependent CTAD placeholder through an alias
// template is its own template (clang: `decltype(AP(t))` and `decltype(S(t))`
// declare two overloads).
template <class T> struct S { S(T); };
template <class T> using AP = S<T *>;
template <class T> using AS = S<T>;
#ifdef B
template <class T> auto f(T t) -> decltype(AP(t));
template <class T> void g(T t) { AP x(t); (void)x; }
template <class T> auto k(T t) -> decltype(AS(t));
#else
template <class T> auto f(T t) -> decltype(S(t));
template <class T> void g(T t) { S x(t); (void)x; }
template <class T> auto k(T t) -> decltype(S(t));
#endif
