#include "side.h"
#ifdef B
template <class T> struct S { using r = __typeof_unqual__(T &); using rr = __typeof_unqual__(T &&); using f = __typeof_unqual__(void(T)); using mp = __typeof_unqual__(int T::*); };
#else
template <class T> struct S { using r = T &; using rr = T &&; using f = void(T); using mp = int T::*; };
#endif
