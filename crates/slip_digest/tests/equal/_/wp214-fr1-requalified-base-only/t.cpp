#include "side.h"
// WP-214 fix round 1 (review): a non-template base requalified in the base list only.
namespace legacy { struct X { X(int); };
#ifdef B
template <class T> struct Mine : legacy::X { Mine() : X(1) {} };
#else
template <class T> struct Mine : X { Mine() : X(1) {} };
#endif
}
