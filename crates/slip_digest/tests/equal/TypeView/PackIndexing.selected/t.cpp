// std: c++26
#include "side.h"
// §4.3 TypeView `PackIndexing.selected`: resolved pack indexing is sugar.
template <class... Ts> struct Box { using R = Ts...[0]; }; Box<int, long> keep;
#ifdef B
int v;
#else
Box<int, long>::R v;
#endif
