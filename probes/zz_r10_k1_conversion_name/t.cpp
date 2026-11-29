#include "side.h"
#ifdef B
struct Conv { operator __typeof_unqual__(_Atomic int)() const; };
#else
struct Conv { operator _Atomic int() const; };
#endif
