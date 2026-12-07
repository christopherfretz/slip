#include "side.h"
// Probe - a namespace-qualified alias as the written conversion target.
namespace ns { template<class...> using void_t = void; }
struct S { operator void*(); };
template<class T> void observe(S s) {
#ifdef B
  (void)s.operator ns::void_t<typename T::missing>*();
#else
  (void)s.operator ns::void_t<typename T::conv>*();
#endif
}
