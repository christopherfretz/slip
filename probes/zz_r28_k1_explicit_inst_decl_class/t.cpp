#include "side.h"
template <class T> struct Y { T m; };
#ifdef B
extern template struct Y<__typeof_unqual__(_Atomic int)>;
#else
extern template struct Y<_Atomic int>;
#endif
Y<_Atomic int> *p;
