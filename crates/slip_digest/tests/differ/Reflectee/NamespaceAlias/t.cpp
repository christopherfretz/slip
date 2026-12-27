// std: c++26
#include "side.h"
// §10.8 Reflectee `NamespaceAlias`: a namespace alias against a type.
template <auto V> struct H;
namespace n {}
namespace m = n;
struct T;
#ifdef B
H<^^T>* x;
#else
H<^^m>* x;
#endif
