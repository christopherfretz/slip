#include "side.h"
namespace n { template <class T> int v = 0; }
namespace m { template <class T> int v = 0; }
#ifdef B
namespace a = m;
#else
namespace a = n;
#endif
template <> int a::v<int> = 2;
int use = n::v<int> + m::v<int>;
