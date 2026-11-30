#include "side.h"
// WP-214 fix round 1 variant: `XX(1)` (A, the global typedef for X) vs `::X(1)` (B) in N::M, which has no dependent base; N::XX (naming Y) is declared after the definition.
struct X { int w = 0; X() {} X(int) { w = 1; } };
typedef X XX;
struct Y { int w = 0; Y() {} Y(int) { w = 2; } };
#ifdef B
namespace N { template<class T> struct M : X, Y { M() : ::X(1) {} }; }
#else
namespace N { template<class T> struct M : X, Y { M() : XX(1) {} }; }
#endif
namespace N { typedef Y XX; }
N::M<int> m;
