#include "side.h"
template <class T> struct X { static int s; };
template <class T> int X<T>::s = 0;
#ifdef B
template <> int X<__typeof_unqual__(_Atomic int)>::s = 5;
#else
template <> int X<_Atomic int>::s = 5;
#endif
