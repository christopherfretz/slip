#include "side.h"
// WP-106 fix round 5 (SF-A, re-check e's g22 side A): a dependent
// `__typeof_unqual__` of an expression, in templates never instantiated,
// next to an `_Atomic` it never meets. Its operand is a profile or an
// expression with no underlying type, which the gate does not take as
// proven (`types::arena_holds_unqual_typeof`'s two defensive arms), so the
// TU is refused whole for K1. Pins those arms (E7, E8, E78).
template <class T> constexpr int k(T &t) { return __is_same(__typeof_unqual__(t), int); }
_Atomic int x;
template <class T> struct Q { static T &r; static constexpr int n = __is_same(__typeof_unqual__(r), int); };
_BitInt(8) v;
