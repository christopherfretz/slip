// std: c++26
// args: -freflection
#include "side.h"
// §4.6 TemplateName `SpliceProfile.0`: reflection template splice profile is unsupported.
template <auto R> struct S { typename [: R :]<int> m; };
