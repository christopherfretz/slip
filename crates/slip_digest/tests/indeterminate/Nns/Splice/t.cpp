// std: c++26
// args: -freflection
#include "side.h"
// §4.6 Nns `Splice`: reflection splice qualifier is unsupported.
template <auto R> struct S { typename [: R :]::x m; };
