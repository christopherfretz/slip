#include "side.h"
template <class T> using Drop = int;
#ifdef B
constexpr bool k = __is_same(Drop<const __typeof_unqual__(_Atomic int)>, int);
#else
constexpr bool k = __is_same(Drop<const _Atomic int>, int);
#endif
int marker =
#ifdef B
 1;
#else
 0;
#endif
