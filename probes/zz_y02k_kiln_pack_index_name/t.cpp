#include "side.h"
template <class... Ts> auto g(Ts... ts) -> decltype(ts...[0]);
#ifdef B
int w = 1;
#else
int w = 0;
#endif
