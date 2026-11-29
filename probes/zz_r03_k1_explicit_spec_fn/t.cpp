#include "side.h"
template <class T> int f() { return 0; }
#ifdef B
template <> int f<__typeof_unqual__(_Atomic int)>() { return 1; }
#else
template <> int f<_Atomic int>() { return 1; }
#endif
int use() { return f<int>(); }
