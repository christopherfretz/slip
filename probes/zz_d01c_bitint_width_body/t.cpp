#include "side.h"
int f() {
#ifdef B
  _BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int)) x = 0;
#else
  _BitInt(8) x = 0;
#endif
  return sizeof(x);
}
#ifdef PROOF
#ifdef B
constexpr int g() { _BitInt(9) x = 0; return sizeof(x); } static_assert(g() == 2);
#else
constexpr int g() { _BitInt(8) x = 0; return sizeof(x); } static_assert(g() == 1);
#endif
#endif
