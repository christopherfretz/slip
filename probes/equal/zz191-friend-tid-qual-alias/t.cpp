#include "side.h"
namespace m { template <class T> struct X {}; }
namespace m2 = m;
struct S {
#ifdef B
    friend struct m2::X<int>;
#else
    friend struct m::X<int>;
#endif
};
