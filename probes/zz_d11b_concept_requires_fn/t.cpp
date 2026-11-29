#include "side.h"
template <class T> concept C = __is_same(T, const int);
#ifdef B
template <class T> requires C<const __typeof_unqual__(_Atomic int)> int f(T) { return 1; }
#else
template <class T> requires C<const _Atomic int> int f(T) { return 1; }
#endif
