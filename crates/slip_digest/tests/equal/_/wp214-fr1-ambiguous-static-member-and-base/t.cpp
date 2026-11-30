#include "side.h"
// WP-214 fix round 1 variant: `X(1)` (A) vs `::X(1)` (B), where the non-dependent base M declares a static data member X beside the base X. Ill-formed: clang 19 rejects A ("member 'X' found in multiple base classes of different types"). Kiln accepts it (a Kiln defect); the class-scope step finds a non-type beside a class. `Type.ident` is out, so the patterns are equal.
struct X { int w = 0; X() {} X(int) { w = 1; } };
struct Y { int w = 0; Y() {} Y(int) { w = 3; } };
struct M { static int X; };
#ifdef B
namespace N { template<class T> struct S : M, ::X, Y { S() : ::X(1) {} }; }
#else
namespace N { template<class T> struct S : M, ::X, Y { S() : X(1) {} }; }
#endif
namespace N { typedef Y X; }
N::S<int> s;
