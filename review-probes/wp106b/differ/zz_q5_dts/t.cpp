#include "side.h"
#ifdef B
template <class T> void g(T, __typeof_unqual__(typename T::template X<int>) *);
#else
template <class T> void g(T, typename T::template X<int> *);
#endif
