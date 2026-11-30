#include "side.h"
// WP-214 fix round 1 variant: `PP(1)` (A) vs `::P(1)` (B), where the non-dependent bases M1 and M2 each declare a typedef PP naming P: the class-scope step merges them (one class, [class.member.lookup]/3) and binds PP, so `Type.ident` is not written though N::PP (naming Y) is declared after the definition (clang 19: P=1 Y=0 on both sides).
struct P { int w = 0; P() {} P(int) { w = 1; } };
struct Y { int w = 0; Y() {} Y(int) { w = 3; } };
struct M1 { typedef P PP; }; struct M2 { typedef P PP; };
typedef P PP;
#ifdef B
namespace N { template<class T> struct S : M1, M2, P, Y { S() : ::P(1) {} }; }
#else
namespace N { template<class T> struct S : M1, M2, P, Y { S() : PP(1) {} }; }
#endif
namespace N { typedef Y PP; }
N::S<int> s;
