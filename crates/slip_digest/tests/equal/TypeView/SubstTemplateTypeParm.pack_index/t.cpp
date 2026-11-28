#include "side.h"
// §4.3 TypeView `SubstTemplateTypeParm.pack_index`: substituted pack elements equal plain types.
template <class... Ts> struct Box { static void f(Ts...); }; Box<int, int> keep;
#ifdef B
void (*v)(int, int);
#else
decltype(&Box<int, int>::f) v;
#endif
