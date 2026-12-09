#include "side.h"
// Review probe (WP-370, Kiln WP-4915): `P(1)` (A) vs `::P(1)` (B). The class-scope step finds base M1's typedef P (naming ::P) and base ::P's injected-class-name: one class, valid (clang 19 accepts both sides). Kiln WP-4915's new ambiguity diagnostic must not reject A.
struct P { int w = 0; P() {} P(int) { w = 1; } };
struct Y { int w = 0; Y() {} Y(int) { w = 3; } };
struct M1 { typedef ::P P; };
#ifdef B
namespace N { template<class T> struct S : M1, ::P, Y { S() : ::P(1) {} }; }
#else
namespace N { template<class T> struct S : M1, ::P, Y { S() : P(1) {} }; }
#endif
namespace N { typedef Y P; }
N::S<int> s;
