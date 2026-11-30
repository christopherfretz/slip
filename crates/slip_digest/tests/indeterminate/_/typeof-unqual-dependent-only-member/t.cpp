#include "side.h"
// WP-106 fix round 5 (SF-A): `typeof-unqual-dependent-only` with only the
// class template's `__typeof_unqual__(r)` (a static member of dependent
// type), so one defensive arm of the gate alone decides the refusal.
_Atomic int x;
template <class T> struct Q { static T &r; static constexpr int n = __is_same(__typeof_unqual__(r), int); };
_BitInt(8) v;
