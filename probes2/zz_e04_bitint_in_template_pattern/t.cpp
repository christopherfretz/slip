#include "side.h"
template <class T> struct P {
#ifdef B
  _BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int)) m;
#else
  _BitInt(8) m;
#endif
};
