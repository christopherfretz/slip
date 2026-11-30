#include "side.h"
template<int I> struct Bb { int w=0; Bb(){} Bb(int v){w=v;} };
template<int T> struct O { template<int U> struct I : Bb<T>, Bb<U> {
#ifdef B
  I() : Bb<U>(1) {}
#else
  I() : Bb<T>(1) {}
#endif
}; };
O<1>::I<2> s;
