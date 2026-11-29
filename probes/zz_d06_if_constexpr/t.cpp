#include "side.h"
int f() {
#ifdef B
  if constexpr (__is_same(__typeof_unqual__(_Atomic int), int)) return 1; else return 0;
#else
  if constexpr (false) return 1; else return 0;
#endif
}
