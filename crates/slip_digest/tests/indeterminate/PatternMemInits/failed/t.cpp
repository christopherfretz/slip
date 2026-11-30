// errors: yes
#include "side.h"
// §9.5 PatternMemInits `failed` (unsupported): a mem-initializer-id the definition cannot resolve; the record is failed and the instantiations add no implicit initializers.
template<class T> struct S { int a; S() : nosuch(1) {} };
