#include "side.h"
template<class U> using Id = U;
struct P { int w=0; P(){} P(int v){w=v;} };
template<class T> struct S : T {
#ifdef B
  S() : T(1) {}
#else
  S() : Id<T>(1) {}
#endif
};
S<P> s;
