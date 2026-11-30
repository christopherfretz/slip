#include "side.h"
// §4.3 TypeView `DeducedTemplateSpecialization.deduced`: dependent CTAD A x(t) against K x(t) (Kiln WP-3710).
template <class T> struct A { A(T); };
template <class T> struct K { K(T); };
#ifdef B
template <class T> void f(T t) { K x(t); (void)x; }
#else
template <class T> void f(T t) { A x(t); (void)x; }
#endif
