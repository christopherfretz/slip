#include "side.h"
#ifdef B
template <class T> int g(T t) { auto l = [x = static_cast<__typeof_unqual__(T)>(t)] { return __is_same(decltype(x), int); }; return l(); }
#else
template <class T> int g(T t) { auto l = [x = static_cast<T>(t)] { return __is_same(decltype(x), int); }; return l(); }
#endif
