#include "side.h"
// WP-106 fix round 4 (SF-1): with MF2's case 1 deleted, a specialisation
// over `_Atomic` or an address space, its members, a friend naming one and
// an explicit instantiation of one are determinate when the unit writes no
// `__typeof_unqual__` (until fix round 3, `indeterminate/_/atomic-
// specialisation-refused`). Side B respells each `_Atomic` argument.
// Fix round 5 (MF-1): the address-space specialisation is gone, since an
// address space anywhere refuses the whole TU for Kiln K9.
template <class T> struct X { struct In {}; static int s; int f(); };
template <class T> int X<T>::s = 0;
#ifdef B
template <> struct X<_Atomic(int)> {};
#else
template <> struct X<_Atomic int> {};
#endif
template <> struct X<int> {};
template <class T> struct Y {};
#ifdef B
template <> struct Y<X<_Atomic long>::In> {};
template <> int X<_Atomic short>::s = 1;
#else
template <> struct Y<X<_Atomic(long)>::In> {};
template <> int X<_Atomic(short)>::s = 1;
#endif
template <class T, class U> struct Q {};
#ifdef B
template <class T> struct Q<T, _Atomic(int)> {};
#else
template <class T> struct Q<T, _Atomic int> {};
#endif
template <> struct Q<int, int> {};
class P { friend struct X<_Atomic(char)>; int k; };
#ifdef B
template struct X<_Atomic unsigned int>;
#else
template struct X<_Atomic(unsigned)>;
#endif
