#include "side.h"
// §4.3 TypeView `SubstTemplateTypeParm.pack_index`: substituted pack elements equal plain types.
template <class... Ts> struct Box { using R = void (*)(Ts...); }; Box<int, int> keep;
#ifdef B
void (*v)(int, int);
#else
Box<int, int>::R v;
#endif
