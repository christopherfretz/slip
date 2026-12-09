// errors: yes
#include "side.h"
// WP-214 fix round 1 variant, side A of what was `equal/` until Kiln WP-4915: `X(1)`, where the non-dependent base M declares a static data member X beside the base X. Ill-formed: clang 19 rejects it ("member 'X' found in multiple base classes of different types"). Kiln accepted it (Kiln defect 2) and its digest wrote the pattern equal to `::X(1)`'s. Since Kiln WP-4915 it diagnoses the class-scope step that finds a non-type beside a class, as clang does, so the record is failed and the unit indeterminate (WP-214 re-check b, N1).
struct X { int w = 0; X() {} X(int) { w = 1; } };
struct Y { int w = 0; Y() {} Y(int) { w = 3; } };
struct M { static int X; };
namespace N { template<class T> struct S : M, ::X, Y { S() : X(1) {} }; }
namespace N { typedef Y X; }
N::S<int> s;
