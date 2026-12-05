#include "side.h"
// WP-241 FR1 (review-241 M3): a qualified friend that names a constructor, not a specialisation, whose prototype parameter holds `sizeof(X)`: `X` binds to `n::X` on side A and to `::X` on side B (the same size). Kiln WP-4018 hands the parameter to the friend too, but the friend's form is not `Specialization`, so T5 does not take it.
struct X { int b; };
namespace n {
#ifndef B
struct X { int a; };
#endif
}
namespace m { struct O { O(int (*)[4]); }; }
namespace n { struct FS { friend ::m::O::O(int (*)[sizeof(X)]); }; }
