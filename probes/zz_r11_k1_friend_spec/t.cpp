#include "side.h"
template <class T> struct Fr { static int g(); };
#ifdef B
class Priv { static constexpr int k = 1; friend struct Fr<__typeof_unqual__(_Atomic int)>; };
#else
class Priv { static constexpr int k = 1; friend struct Fr<_Atomic int>; };
#endif
