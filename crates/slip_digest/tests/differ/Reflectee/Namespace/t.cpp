// std: c++26
#include "side.h"
// §10.8 Reflectee `Namespace`: a namespace against an alias of it.
template <auto V> struct H;
namespace n {}
namespace m = n;
#ifdef B
H<^^m>* x;
#else
H<^^n>* x;
#endif
