#include "side.h"
// §4.3 TypeView `TemplateSpecialization.alias`: alias template specialisation is sugar (§4.2 rule 2).
template <class T> using Id = T;
#ifdef B
int v;
#else
Id<int> v;
#endif
