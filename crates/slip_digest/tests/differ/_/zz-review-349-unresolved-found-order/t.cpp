// std: c++20
#include "side.h"
// Review control (WP-349): the definition-context lookup of a dependent
// unqualified call. `h(long)` is declared before the template on side A
// (found at the definition) and after it on side B (not found). Pattern
// only, as `zz-review-349-owner-member-order`.
namespace q { struct S {}; }
#ifndef B
int h(long);
#endif
template <class T> int g(T t) { return h(t); }
#ifdef B
int h(long);
#endif
