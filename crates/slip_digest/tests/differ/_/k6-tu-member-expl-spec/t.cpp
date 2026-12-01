#include "side.h"
// std: c++20
// WP-191 fix round 5 (variants of the class, through the digest): Kiln
// K-e1: the same for a member constructor template of a class template
// specialization (`template <> template <>`). Clang's answer differs
// between the pair's sides (`-DPROOF='A'` and `-DB -DPROOF='B'`);
// Kiln's did not. Before WP-218 every unit of the TU was refused
// (`walk::refuse_k6_tu`).
template <class T, class U> constexpr bool operator==(const T&, const U&) { return true; }
// a dependency that stays in the old root
// WP-218: Kiln WP-3794 (`da7f2a3ba`) fixed K-e1 at `76435783a`: an explicit specialization keeps the template's evaluated explicit-specifier,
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
template <class T> struct MS { template <class U> explicit(!(U{} == U{})) MS(U); };
template <> template <> MS<int>::MS(NS::X);
template <bool> struct Pk { using t = int; };
template <> struct Pk<true> { using t = long; };
Pk<__is_convertible(NS::X, MS<int>)>::t vc = 0;
#ifdef PROOF
static_assert(__is_same(decltype(vc), int) == (PROOF == 'A'));
#endif
