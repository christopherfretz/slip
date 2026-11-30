#include "side.h"
// a constructor template of a non-template class, member typedef after it
struct X { int w=0; X(){} X(int){w=1;} };
struct Y { int w=0; Y(){} Y(int){w=2;} };
typedef X Z;
struct S : X, Y {
#ifdef B
  template<class U> S(U) : X(1) {}
#else
  template<class U> S(U) : Z(1) {}
#endif
  typedef Y Z; };
S s(0);
