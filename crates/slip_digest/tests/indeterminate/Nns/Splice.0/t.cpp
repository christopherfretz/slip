// std: c++26
// args: -freflection
#include "side.h"
// §4.6 Nns `Splice.0`: reflection splice qualifier operand is unsupported.
template <auto R> struct S { typename [: R :]::x m; };
