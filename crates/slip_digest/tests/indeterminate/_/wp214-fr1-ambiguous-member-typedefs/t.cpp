// errors: yes
#include "side.h"
// WP-214 fix round 1 variant, side A of what was `equal/` until Kiln WP-4915: `PP(1)`, where the non-dependent bases M1 and M2 declare typedefs PP naming P and Q. Ill-formed: clang 19 rejects it ("member 'PP' found in multiple base classes of different types"). Kiln accepted it (Kiln defect 2) and its digest wrote the pattern equal to `::P(1)`'s. Since Kiln WP-4915 it diagnoses the ambiguous class-scope step as clang does, so the record is failed and the unit indeterminate (WP-214 re-check b, N1).
struct P { int w = 0; P() {} P(int) { w = 1; } };
struct Q { int w = 0; Q() {} Q(int) { w = 2; } };
struct Y { int w = 0; Y() {} Y(int) { w = 3; } };
struct M1 { typedef P PP; }; struct M2 { typedef Q PP; };
typedef P PP;
namespace N { template<class T> struct S : M1, M2, P, Q, Y { S() : PP(1) {} }; }
namespace N { typedef Y PP; }
N::S<int> s;
