#include "side.h"
// WP-106 fix round 3 (MF2, spec/landed/digest/WP-106.md "Fix round 3"):
// Kiln K1 keeps `_Atomic` in the canonical arguments, and does not keep the
// written arguments of a later declaration (K4), a declarator qualifier
// (K5) or a friend's name, so each declaration below is refused though
// none is written with `__typeof_unqual__` (the over-refusal). `X<int>`,
// `Q<int, int>` and the plain members are not.
template <class T> struct X { struct In {}; static int s; int f(); };
template <class T> int X<T>::s = 0;
template <> struct X<_Atomic int> {};
template <> struct X<__attribute__((address_space(1))) int> {};
template <> struct X<int> {};
template <class T> struct Y {};
template <> struct Y<X<_Atomic(long)>::In> {};
template <> int X<_Atomic(short)>::s = 1;
template <class T, class U> struct Q {};
template <class T> struct Q<T, _Atomic int> {};
template <> struct Q<int, int> {};
class P { friend struct X<_Atomic(char)>; int k; };
template struct X<_Atomic(unsigned)>;
