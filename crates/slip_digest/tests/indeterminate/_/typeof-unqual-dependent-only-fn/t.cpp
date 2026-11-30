#include "side.h"
// WP-106 fix round 5 (SF-A): `typeof-unqual-dependent-only` with only the
// function template's `__typeof_unqual__(t)` (a parameter of dependent
// type), so one defensive arm of the gate alone decides the refusal.
template <class T> constexpr int k(T &t) { return __is_same(__typeof_unqual__(t), int); }
_Atomic int x;
_BitInt(8) v;
