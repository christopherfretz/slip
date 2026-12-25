// std: c++26
#include "side.h"
// §10.8 Reflectee `NamespaceAlias.0`: two aliases of one namespace.
template <auto V> struct H;
namespace n {}
namespace m = n;
namespace o = n;
#ifdef B
H<^^o>* x;
#else
H<^^m>* x;
#endif
