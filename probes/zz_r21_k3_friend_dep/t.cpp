#include "side.h"
template <class V> struct FrT { static int g(); };
#ifdef B
template <class T> class PrivT { static constexpr int k = 1; friend struct FrT<__typeof_unqual__(T)>; };
#else
template <class T> class PrivT { static constexpr int k = 1; friend struct FrT<T>; };
#endif
