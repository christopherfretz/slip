#include "side.h"
template<int I> struct Bb { int w=0; Bb(){} Bb(int v){w=v;} Bb(int a,int b){w=a*10+b;} };
template<class... Bs> struct S : Bs... {
  template<class... A> S(A... a)
#ifdef B
  : Bs(a...)... {}
#else
  : Bs(a)... {}
#endif
};
S<Bb<0>,Bb<1>> s(1,2);
