// std: c++20
#include "side.h"
// PR #61 FR1 (SF-3): K1 folded/unkept positions against pre-WP-3735 readings
// (`_Atomic` kept): clang++-19 gives the two sides different meanings, so each
// unit differs.
struct S3 { char c[3]; };
template <int N> struct I { static constexpr int v = N; };
template <class T> struct Box { T m; };
template <class T> struct P {};
template <class V> struct W { static constexpr bool v = __is_same(V, int); };
using UQ = __typeof_unqual__(_Atomic int);
using UQA = __typeof_unqual__(const _Atomic S3);
#ifdef B
_BitInt(8) w1;
I<4> w3;
int w4[5];
void f5() noexcept(false);
Box<_Atomic int> w6;
template <> struct P<_Atomic int> { int x; };
struct D7 : Box<_Atomic int> {};
template <class T, int = 4> struct NT {};
NT<int> w8;
int w10[1];
void f11() noexcept(false);
#else
_BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int)) w1;
I<sizeof(UQA)> w3;
int w4[sizeof(UQA) + 1];
void f5() noexcept(__is_same(UQ, int));
Box<UQ> w6;
template <> struct P<UQ> { int x; };
struct D7 : Box<UQ> {};
template <class T, int = sizeof(UQA)> struct NT {};
NT<int> w8;
int w10[W<UQ>::v ? 2 : 1];
void f11() noexcept(W<UQ>::v);
#endif
