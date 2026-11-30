#include "side.h"
// WP-106 fix round 3 (MF2): K1 where Kiln keeps no written form. The
// definition of `X<false>` is written `X<__is_same(U, int)>` (clang:
// `X<true>`), and Kiln keeps the arguments of its first declaration only
// (K4); the qualifier of a member specialisation (K5) and the name a
// friend befriends hold the same value. The canonical arguments hold no
// `_Atomic`: the unit holds both a `__typeof_unqual__` of `_Atomic` and
// so each such position is refused.
using U = __typeof_unqual__(_Atomic int);
template <bool> struct X { static int s; int f(); };
template <bool b> int X<b>::s = 0;
template <> struct X<false>;
template <> struct X<__is_same(U, int)> { int f(); };
int X<__is_same(U, int)>::f() { return 1; }
template <class T> struct Z { static int s; };
template <class T> int Z<T>::s = 0;
template <> int Z<X<__is_same(U, int)>>::s = 5;
class P { friend int X<__is_same(U, int)>::f(); int k; };
template <class T> struct Pa {};
template <class T> struct Pa<T *>;
template <class T> struct Pa<T *> {};
