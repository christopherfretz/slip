#include "side.h"
// WP-241 (Kiln WP-4018 variant): a qualified friend specialisation whose declarator holds a type name in a slot Kiln does not keep: `X` binds to `n::X` on side A and to `::X` on side B (the same size). The friend owns the prototype `ParmVar`; T5 writes its entries in the friend's unit.
struct X { int b; };
namespace n {
#ifndef B
struct X { int a; };
#endif
template <class T> void ftn(T) {}
}
namespace m { struct FQ { friend void ::n::ftn<>(int (*)[sizeof(X)]); }; }
