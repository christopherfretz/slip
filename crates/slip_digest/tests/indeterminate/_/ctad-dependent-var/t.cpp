#include "side.h"
// WP-106 defect #2 guard: dependent CTAD variable drops template name in Kiln canonicalisation -> indeterminate.
template <class T> struct A { A(T); };
template <class T> void f(T t) { A x(t); }
