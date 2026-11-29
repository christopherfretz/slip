#include "side.h"
template <class T> int f(T *, T);
#ifdef B
template <class T> int f(T *, __typeof_unqual__(T)) { return 1; }
#else
template <class T> int f(T *, T) { return 1; }
#endif
