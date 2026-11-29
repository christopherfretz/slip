#include "side.h"
int f() {
#ifdef B
  return sizeof((_BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int)))0);
#else
  return sizeof((_BitInt(8))0);
#endif
}
