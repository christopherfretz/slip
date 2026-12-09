#include "side.h"
// Review probe (WP-370, Kiln WP-4915): `PP(1)` (A) vs `::P(1)` (B). Base M2 declares an alias-declaration PP and base M3 a typedef PP, both naming ::P: one class, valid (clang 19 accepts both sides). Kiln WP-4915's new ambiguity diagnostic must not reject A.
struct P { int w = 0; P() {} P(int) { w = 1; } };
struct Y { int w = 0; Y() {} Y(int) { w = 3; } };
struct M2 { using PP = ::P; }; struct M3 { typedef ::P PP; };
typedef P PP;
#ifdef B
namespace N { template<class T> struct S : M2, M3, ::P, Y { S() : ::P(1) {} }; }
#else
namespace N { template<class T> struct S : M2, M3, ::P, Y { S() : PP(1) {} }; }
#endif
namespace N { typedef Y PP; }
N::S<int> s;
