#include "side.h"
// std: c++20
// WP-191 fix round 5 (variants of the class, through the digest): a
// local CTAD variable in a function template instantiated for `NS::X`.
// Clang's answer differs between the pair's sides (`-DPROOF='A'` and
// `-DB -DPROOF='B'`); Kiln's did not. Before WP-218 every unit of the TU was refused
// (`walk::refuse_k6_tu`).
template <class T, class U> constexpr bool operator==(const T&, const U&) { return true; }
// a dependency that stays in the old root
// WP-218: Kiln WP-3794 (`da7f2a3ba`) fixed K6 at `76435783a`: a synthesized deduction guide keeps and evaluates the constructor's explicit-specifier,
// so the TU is no longer refused and the pair differs as clang 19 reads it
// (the deduced types checked against clang; `-DPROOF` where the file has it).
namespace old { template <class T> constexpr bool operator==(const T&, const T&) { return false; } }
#ifndef B
namespace old { struct X {}; }
#else
namespace nu { struct X {}; }
#endif
#ifndef B
#define NS old
#else
#define NS nu
#endif
template <class T> struct W { T t; };
template <class T> struct Un { using type = T; };
template <class T> struct Un<W<T>> { using type = int; };
template <class T> struct H { H(T); explicit(!(typename Un<T>::type{} == typename Un<T>::type{})) H(W<T>); };
template <class V> constexpr int tag = 0;
template <class T> constexpr int tag<H<W<T>>> = 1;
template <class T> int g(T) { H v = W<T>{}; return tag<decltype(v)>; }
int use = g(NS::X{});
#ifdef PROOF
template <class T> auto gt(T) { H v = W<T>{}; return v; }
static_assert(tag<decltype(gt(NS::X{}))> == (PROOF == 'A'));
#endif
