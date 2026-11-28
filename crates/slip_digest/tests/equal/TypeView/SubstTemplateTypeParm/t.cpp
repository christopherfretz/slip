#include "side.h"
// §4.3 TypeView `SubstTemplateTypeParm`: sugar over replacement.
template <class T> struct Box { using R = T; }; Box<int> keep;
#ifdef B
int v;
#else
Box<int>::R v;
#endif
