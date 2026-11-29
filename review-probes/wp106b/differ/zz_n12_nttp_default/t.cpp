#include "side.h"
template <class T> using U = __typeof_unqual__(T);
#ifdef B
template <class T, int N = __is_const(U<T>)> int g(T) { return N; }
#else
template <class T, int N = __is_const(T)> int g(T) { return N; }
#endif
