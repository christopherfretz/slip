// errors: yes
#include "side.h"
// §9.5 PatternMemInitId `Ident` (unsupported): an identifier the definition could not resolve, kept in a failed record (the class has no dependent base, so no instantiation can find it).
template<class T> struct S { int a; S() : a(1), nosuch(2) {} };
