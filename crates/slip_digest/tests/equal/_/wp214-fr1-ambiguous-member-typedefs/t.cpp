#include "side.h"
// WP-214 fix round 1 variant: `PP(1)` (A) vs `::P(1)` (B), where the non-dependent bases M1 and M2 declare typedefs PP naming P and Q. Ill-formed: clang 19 rejects A ("member 'PP' found in multiple base classes of different types"). Kiln accepts it (a Kiln defect); its class-scope step is ambiguous and it falls back to ordinary lookup. `Type.ident` is out, so the patterns are equal.
struct P { int w = 0; P() {} P(int) { w = 1; } };
struct Q { int w = 0; Q() {} Q(int) { w = 2; } };
struct Y { int w = 0; Y() {} Y(int) { w = 3; } };
struct M1 { typedef P PP; }; struct M2 { typedef Q PP; };
typedef P PP;
#ifdef B
namespace N { template<class T> struct S : M1, M2, P, Q, Y { S() : ::P(1) {} }; }
#else
namespace N { template<class T> struct S : M1, M2, P, Q, Y { S() : PP(1) {} }; }
#endif
namespace N { typedef Y PP; }
N::S<int> s;
