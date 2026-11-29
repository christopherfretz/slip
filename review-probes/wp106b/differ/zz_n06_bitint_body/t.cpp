#include "side.h"
template <class T> using U = __typeof_unqual__(T);
#ifdef B
template <class T> int g(T) { using X = _BitInt(8 + __is_same(U<T>, int)); return (int)(X)256; }
#else
template <class T> int g(T) { using X = _BitInt(8 + __is_same(T, int)); return (int)(X)256; }
#endif
