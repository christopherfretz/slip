#include "side.h"
// WP-106 fix round 3 (SF-C, r26, mutant Y24b): K1 in the second of three
// declarations of a function; every declaration is read for the key.
void h(const _Atomic int *);
void h(const __typeof_unqual__(_Atomic int) *);
void h(const _Atomic int *) {}
