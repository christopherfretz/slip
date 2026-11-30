#include "side.h"
// §4.3 TypeView `TemplateSpecialization.alias`: alias template specialisation is sugar (§4.2 rule 2).
template <class T> struct Box { template <class U> using Id = U; using R = Id<T>; }; Box<int> keep;
#ifdef B
int v;
#else
Box<int>::R v;
#endif
