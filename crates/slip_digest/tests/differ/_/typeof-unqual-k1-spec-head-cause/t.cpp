#include "side.h"
// WP-106 fix round 3 (MF1): K1 in the written arguments of a class explicit
// specialisation (`templ_link`, the arguments as written): flagged with the
// scan's cause on both sides, before MF2's refusal of the same unit.
using UQ = __typeof_unqual__(_Atomic int);
template <class T> struct X {};
#ifdef B
template <> struct X<UQ> { int a; };
long m;
#else
template <> struct X<UQ> { int a; };
int m;
#endif
