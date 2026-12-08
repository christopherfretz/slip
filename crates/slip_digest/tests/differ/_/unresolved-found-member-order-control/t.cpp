// std: c++20
#include "side.h"
// Control for `differ/TemplateTables/dependent_using_owner`: declaration
// order decides the definition-context lookup of a dependent unqualified
// call. `h(long)` is declared before the template on side A (found at the
// definition) and after it on side B (not found). Pattern only; `g`
// differs by its found set, as `N::v` must by its owner.
namespace q { struct S {}; }
#ifndef B
int h(long);
#endif
template <class T> int g(T t) { return h(t); }
#ifdef B
int h(long);
#endif
