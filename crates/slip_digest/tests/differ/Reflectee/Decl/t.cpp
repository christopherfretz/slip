// std: c++26
#include "side.h"
// §10.8 Reflectee `Decl`: a variable against a namespace.
template <auto V> struct H;
extern int v;
namespace n {}
#ifdef B
H<^^n>* x;
#else
H<^^v>* x;
#endif
