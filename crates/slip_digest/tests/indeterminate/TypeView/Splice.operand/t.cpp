// std: c++26
// args: -freflection
#include "side.h"
// §4.3 TypeView `Splice.operand`: reflection splice operand is unsupported.
template <auto R> struct S { typename [: R :] m; };
