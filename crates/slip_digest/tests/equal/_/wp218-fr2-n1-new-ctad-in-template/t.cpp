#include "side.h"
// std: c++20
// WP-218 fix round 2, N-1 (fixed in WP-233 by Kiln WP-3880, pin 7445c40de):
// `auto *p = new H2(t);` in a function template now parses cleanly and deduces
// `H2<int> *`, matching clang 19.
template <class T> struct H2 { T t; constexpr H2(T x) : t(x) {} };
template <class T> void f(T t) { auto *p = new H2(t); delete p; }
void u() { f(1); }
