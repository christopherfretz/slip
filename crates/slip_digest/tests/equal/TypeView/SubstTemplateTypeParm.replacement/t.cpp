#include "side.h"
// §4.3 TypeView `SubstTemplateTypeParm.replacement`: sugared against canonical replacement.
using I = int; template <class T> struct Box { using R = T; };
#ifdef B
Box<int>::R v;
#else
Box<I>::R v;
#endif
