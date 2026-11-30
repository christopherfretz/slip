#include "side.h"
// WP-214 fix round 1 (review SF1): a non-template base requalified in the mem-initializer only (`X(1)` vs `legacy::X(1)`): both name legacy::X, and Mine has no dependent base, so no instantiation can find another X.
namespace legacy { struct X { X(int); };
#ifdef B
template <class T> struct Mine : X { Mine() : legacy::X(1) {} };
#else
template <class T> struct Mine : X { Mine() : X(1) {} };
#endif
}
