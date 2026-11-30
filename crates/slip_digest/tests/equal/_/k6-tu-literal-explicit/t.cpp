#include "side.h"
// WP-191 fix round 5: a literal `explicit(true)` or `explicit(false)` is
// no source of the K6 refusal (`walk::refuse_k6_tu`), and Kiln keeps it
// on a synthesized guide and on an explicit specialization, as clang
// does. Copy-initialization CTAD through the implicit guides of a class
// template, and an explicit specialization of a constructor template
// read by `__is_convertible`, stay determinate. Side B spaces the same
// declarations differently.
template <class T> struct W { T t; };
template <class T> struct H { H(T); explicit(true) H(W<T>); };
template <class T> struct K { K(T); explicit(false) K(W<T>); };
struct X {};
struct S { template <class U> explicit(true) S(U); };
template <> S::S(X);
template <bool> struct Pk { using t = int; };
template <> struct Pk<true> { using t = long; };
#ifdef B
H  v3 = W<X>{ };
K  v5 = W<X>{ };
Pk<__is_convertible( X, S )>::t  v4 = 0;
#else
H v3 = W<X>{};
K v5 = W<X>{};
Pk<__is_convertible(X, S)>::t v4 = 0;
#endif
#ifdef PROOF
static_assert(__is_same(decltype(v3), H<W<X>>));
static_assert(__is_same(decltype(v5), K<X>));
static_assert(__is_same(decltype(v4), int));
#endif
