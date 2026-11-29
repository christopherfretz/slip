#include "side.h"
#ifdef B
template <class T> void g(__typeof_unqual__(T *));
#else
template <class T> void g(T *);
#endif
