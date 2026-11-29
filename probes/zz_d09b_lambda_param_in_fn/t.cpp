#include "side.h"
int f() {
#ifdef B
  auto l = [](__typeof_unqual__(_Atomic int) x) { return sizeof(x); };
#else
  auto l = [](_Atomic int x) { return sizeof(x); };
#endif
  return l(0);
}
