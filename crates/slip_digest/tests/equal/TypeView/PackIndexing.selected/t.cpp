// std: c++26
#include "side.h"
// §4.3 TypeView `PackIndexing.selected`: resolved pack indexing is sugar.
template <class... Ts> using First = Ts...[0];
#ifdef B
int v;
#else
First<int, long> v;
#endif
