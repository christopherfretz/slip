#include "side.h"
// §4.3 TypeView `TemplateSpecialization.underlying`: non-dependent spec sugar against record.
template <class T> struct A {};
#ifdef B
template <> struct A<int> { A<int> *p; };
#else
template <> struct A<int> { A *p; };
#endif
