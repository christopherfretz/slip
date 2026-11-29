#include "side.h"
template <class T> int f() { return sizeof(T); }
#ifdef B
template int f<__typeof_unqual__(_Atomic int)>();
#else
template int f<_Atomic int>();
#endif
