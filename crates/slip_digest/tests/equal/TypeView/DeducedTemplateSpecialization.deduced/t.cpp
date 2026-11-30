#include "side.h"
// §4.3 TypeView `DeducedTemplateSpecialization.deduced`: deduced CTAD is sugar.
template <class T> struct A { A(T); };
#ifdef B
A<int> v(1);
#else
A v(1);
#endif
