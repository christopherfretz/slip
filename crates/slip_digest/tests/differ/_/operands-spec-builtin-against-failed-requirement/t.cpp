#include "side.h"
// WP-156 fix round 5 (ruling 1b): a specialisation's row that names nothing is
// written. The concept's `t + t` is built in for the enumeration on side A; for
// the class on side B the requirement fails and Kiln keeps no row for it. The
// operand unit is on side A only, under a parent both sides have: verify reports
// it (`spec/verify.md` §4 step 3, pitfall N55 end to end).
template <class T> concept Add = requires (T t) { t + t; } || sizeof(T) > 0;
#ifndef B
enum E { e0 };
#else
struct E {};
#endif
static_assert(Add<E>);
