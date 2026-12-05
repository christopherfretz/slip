#include "side.h"
// §9.5 PatternMemInitArgs `Paren.args`: a second argument.
template<class T> struct Bs { Bs(int); Bs(int, int); };
#ifdef B
template<class T> struct S : Bs<T> { S() : Bs<T>(1, 2) {} };
#else
template<class T> struct S : Bs<T> { S() : Bs<T>(1) {} };
#endif
