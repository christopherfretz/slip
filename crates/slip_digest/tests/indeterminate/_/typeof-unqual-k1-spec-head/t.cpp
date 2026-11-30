#include "side.h"
// WP-106 fix round 3 (MF1), a differ pair until fix round 4: K1 in the
// written arguments of a class explicit specialisation (`templ_link`, the
// arguments as written). Fix round 4 (MF) refuses every unit of a unit
// holding K1 sugar (`walk::refuse_k1_tu`), so nothing here is determinate.
using UQ = __typeof_unqual__(_Atomic int);
template <class T> struct X {};
template <> struct X<UQ> { int a; };
int m;
