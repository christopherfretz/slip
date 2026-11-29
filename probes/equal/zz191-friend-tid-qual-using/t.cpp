#include "side.h"
namespace m { template <class T> struct X {}; }
using m::X;
struct S {
#ifdef B
    friend struct X<int>;
#else
    friend struct m::X<int>;
#endif
};
