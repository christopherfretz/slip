#include "side.h"
// WP-267 (WP-153 §8 `subst-operator`; Form R passes it at stage a): the
// operator `<<` the match selects moves from `a::` to `::`.
namespace a {
struct X {};
#ifndef B
int operator<<(X, X);
#endif
}
#ifdef B
int operator<<(a::X, a::X);
#endif
template <class...> using void_t = void;
template <class T> T val();
template <class T, class = void> struct shl { static const int v = 0; };
template <class T> struct shl<T, void_t<decltype(val<T>() << val<T>())>> { static const int v = 1; };
static_assert(shl<a::X>::v == 1);
int u = shl<a::X>::v;
