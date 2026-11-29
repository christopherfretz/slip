#include "side.h"
namespace n { template <class T> int g(T) { return 0; } }
#ifdef B
template <> int n::g<int>(int) { return 1; }
#else
namespace n { template <> int g<int>(int) { return 1; } }
#endif
int use = n::g(1);
