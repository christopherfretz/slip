// std: c++26
// args: -freflection
#include "side.h"
// §4.6 TemplateName `SpliceProfile`: reflection template splice is unsupported.
template <auto R> struct S { typename [: R :]<int> m; };
