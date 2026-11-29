#include "side.h"
namespace m { template <class T> struct X {}; }
namespace k { template <class T> struct X {}; }
struct S {
#ifdef B
    friend struct k::X<int>;
#else
    friend struct m::X<int>;
#endif
};
