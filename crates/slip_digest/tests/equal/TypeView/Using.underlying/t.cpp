#include "side.h"
// §4.3 TypeView `Using.underlying`: using-type against underlying.
namespace a { struct S {}; } using a::S;
#ifdef B
a::S v;
#else
S v;
#endif
