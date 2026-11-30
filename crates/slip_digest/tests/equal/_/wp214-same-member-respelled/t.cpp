#include "side.h"
// WP-214: the same pattern mem-initializers, laid out differently (PatternMemInits `colon`, PatternMemInit `loc`/`end`, PatternMemInitArgs `Paren.lparen`/`Paren.rparen` are out).
#ifdef B
template<class T> struct S { int a; union { int u; }; S()
  :   a ( 1 )
  {}
};
#else
template<class T> struct S { int a; union { int u; }; S() : a(1) {} };
#endif
