#include "side.h"
// WP-136 / WP-191 (Kiln WP-3697): a SFINAE partial-specialisation ambiguity
// on `a::X<a::S, a::S>` followed by an explicit specialisation
// `template <> struct a::X<a::S, a::S>` (side A) vs no prior SFINAE attempt
// (side B). Since Kiln WP-3697 clears `INVALID` + `ClassPartialAmbiguity` on
// the explicit specialisation, both sides are determinate and equal.
namespace a {
struct S {};
template <class T, class U> struct X {};
template <class T> struct X<T, S> { using t = int; };
template <class U> struct X<S, U> { using t = int; };
template <class T> auto probe(T) -> typename X<T, S>::t;
}
int probe(...);
int u() {
#ifdef B
    return ::probe(a::S{});
#else
    return probe(a::S{});
#endif
}
template <> struct a::X<a::S, a::S> { using t = int; };
a::X<a::S, a::S>::t after = 0;
