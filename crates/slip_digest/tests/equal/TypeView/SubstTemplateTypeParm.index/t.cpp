#include "side.h"
// §4.3 TypeView `SubstTemplateTypeParm.index`: index 0 against index 1 yielding int.
template <class T, class U> struct Box { using R1 = T; using R2 = U; };
#ifdef B
Box<int, int>::R2 v;
#else
Box<int, int>::R1 v;
#endif
