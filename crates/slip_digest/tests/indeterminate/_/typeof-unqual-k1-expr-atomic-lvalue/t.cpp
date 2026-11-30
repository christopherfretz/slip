#include "side.h"
// WP-106 fix round 3 (SF-C, y35, mutant Y35): `__typeof_unqual__` of an
// lvalue of type `_Atomic int` (clang: `int`; Kiln K1: `_Atomic int`).
extern _Atomic int ai;
__typeof_unqual__(ai) v;
