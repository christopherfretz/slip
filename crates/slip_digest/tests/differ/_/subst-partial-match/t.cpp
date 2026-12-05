#include "side.h"
// WP-267 (WP-153 §8 `subst-partial-match`, stage a): the partial matches on
// both sides with the same arguments; only what `swap` binds in its
// argument list moves (from `a::swap` to `::swap`). The substitution unit
// of the match differs.
namespace a {
struct X {};
#ifndef B
void swap(X &, X &);
#endif
}
#ifdef B
void swap(a::X &, a::X &);
#endif
template <class...> using void_t = void;
template <class T> T &ref();
template <class T, class = void> struct swappable { static const int v = 0; };
template <class T>
struct swappable<T, void_t<decltype(swap(ref<T>(), ref<T>()))>> { static const int v = 1; };
static_assert(swappable<a::X>::v == 1);
int u = swappable<a::X>::v;
