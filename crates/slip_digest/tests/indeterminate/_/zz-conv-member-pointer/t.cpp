#include "side.h"
// Probe - a member-pointer written conversion target (the fallback arm).
template<class...> using S_t = struct S;
struct S { int m; operator int S::*(); };
template<class T> void observe(S s) {
#ifdef B
  (void)s.operator int S_t<typename T::missing>::*();
#else
  (void)s.operator int S_t<typename T::conv>::*();
#endif
}
