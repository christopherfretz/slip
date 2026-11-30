// std: c++20
#include "side.h"
// Review of PR #61: K1 (and K8, folded values) positions read as clang reads
// them at the new pin: `__typeof_unqual__` strips `_Atomic` (sizeof(_Atomic S3)
// is 4, of the stripped S3 is 3).
struct S3 { char c[3]; };
template <int N> struct I { static constexpr int v = N; };
template <class T> struct Box { T m; };
template <class T> struct P {};
using UQ = __typeof_unqual__(_Atomic int);
using UQA = __typeof_unqual__(const _Atomic S3);
#ifdef B
_BitInt(9) w1;
I<3> w3;
int w4[4];
void f5() noexcept(true);
Box<int> w6;
template <> struct P<int> { int x; };
struct D7 : Box<int> {};
template <class T, int = 3> struct NT {};
NT<int> w8;
template <class T> struct PS {};
template <class T> struct PS<Box<T>> { int y; };
PS<Box<int>> w9;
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
template <class T> struct PS {};
template <class T> struct PS<Box<T>> { int y; };
PS<Box<UQ>> w9;
#endif
#ifdef PROOF
static_assert(sizeof(_Atomic S3) == 4 && sizeof(UQA) == 3);
static_assert(__is_same(decltype(w1), _BitInt(9)) && I<sizeof(UQA)>::v == 3);
static_assert(noexcept(f5()) && __is_same(UQ, int));
#endif
