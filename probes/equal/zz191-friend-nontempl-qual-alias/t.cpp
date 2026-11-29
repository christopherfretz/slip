#include "side.h"
namespace m { struct Y {}; }
namespace m2 = m;
struct S {
#ifdef B
    friend struct m2::Y;
#else
    friend struct m::Y;
#endif
};
