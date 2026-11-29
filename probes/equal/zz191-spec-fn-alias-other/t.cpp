#include "side.h"
namespace n { template <class T> int g(T) { return 0; } }
namespace m { template <class T> int g(T) { return 0; } }
#ifdef B
namespace a = m;
#else
namespace a = n;
#endif
template <> int a::g<int>(int) { return 1; }
int use = n::g(1) + m::g(1);
