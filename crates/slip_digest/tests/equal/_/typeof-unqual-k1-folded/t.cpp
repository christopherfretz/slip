// std: c++20
#include "side.h"
// PR #61 FR1 (SF-3): K1 folded/unkept/redecl/spec positions read as clang++-19
// reads them at Kiln WP-3735 (`__typeof_unqual__` strips `_Atomic`:
// sizeof(_Atomic S3) == 4, sizeof(UQA) == 3).
struct S3 { char c[3]; };
template <int N> struct I { static constexpr int v = N; };
template <class T> struct Box { T m; };
template <class T> struct P {};
template <class V> struct W { static constexpr bool v = __is_same(V, int); };
using UQ = __typeof_unqual__(_Atomic int);
using UQA = __typeof_unqual__(const _Atomic S3);
#ifdef B
_BitInt(9) w1;
int w4[4];
void f5() noexcept(true);
Box<int> w6;
template <> struct P<int> { int x; };
struct D7 : Box<int> {};
template <class T> struct PS {};
template <class T> struct PS<Box<T>> { int y; };
PS<Box<int>> w9;
void f12(const int *);
void f12(const int *);
void f12(const int *) {}
#else
_BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int)) w1;
int w4[sizeof(UQA) + 1];
void f5() noexcept(__is_same(UQ, int));
Box<UQ> w6;
template <> struct P<UQ> { int x; };
struct D7 : Box<UQ> {};
template <class T> struct PS {};
template <class T> struct PS<Box<T>> { int y; };
PS<Box<UQ>> w9;
void f12(const int *);
void f12(const __typeof_unqual__(_Atomic int) *);
void f12(const int *) {}
#endif
static_assert(
    sizeof(_Atomic S3) == 4 &&
    sizeof(UQA) == 3 &&
    I<sizeof(UQA)>::v == 3 &&
    W<UQ>::v &&
    __is_same(UQ, int)
);
