#include "side.h"
// Probe - the written conversion target inside a concept's requires-expression.
template<class...> using void_t = void;
struct S { operator void*(); };
template<class T> concept C = requires(S s) {
#ifdef B
  s.operator void_t<typename T::missing>*();
#else
  s.operator void_t<typename T::conv>*();
#endif
};
