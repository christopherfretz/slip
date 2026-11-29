#include "side.h"
namespace n { template <class T> int v = 0; }
#ifdef B
template <> int n::v<int> = 2;
#else
namespace n { template <> int v<int> = 2; }
#endif
int use = n::v<int>;
