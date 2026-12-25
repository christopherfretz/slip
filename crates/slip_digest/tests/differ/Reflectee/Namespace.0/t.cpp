// std: c++26
#include "side.h"
// §10.8 Reflectee `Namespace.0`: two namespaces.
template <auto V> struct H;
namespace n {}
namespace m {}
#ifdef B
H<^^m>* x;
#else
H<^^n>* x;
#endif
