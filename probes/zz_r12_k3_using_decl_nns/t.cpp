#include "side.h"
template <class V> struct Bs { static constexpr int foo = __is_same(V, int); };
#ifdef B
template <class T> struct DB : Bs<T>, Bs<int> { using Bs<__typeof_unqual__(T)>::foo; };
#else
template <class T> struct DB : Bs<T>, Bs<int> { using Bs<T>::foo; };
#endif
