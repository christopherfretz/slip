#include "side.h"
// WP-214 fix round 1 variant: `XX(1)` (A, a typedef of N) vs `N::X(1)` (B) in N::M, which has no dependent base, instantiated from namespace K where XX names Y (clang 19: X=1 Y=0 on both sides; Kiln too).
namespace N { struct X { int w = 0; X() {} X(int) { w = 1; } }; typedef X XX;
#ifdef B
  template<class T> struct M : X { M() : N::X(1) {} }; }
#else
  template<class T> struct M : X { M() : XX(1) {} }; }
#endif
struct Y { int w = 0; Y() {} Y(int) { w = 2; } };
namespace K { typedef Y XX; struct D : N::M<int>, Y { }; D d; }
