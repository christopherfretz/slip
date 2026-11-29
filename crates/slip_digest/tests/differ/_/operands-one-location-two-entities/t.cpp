#include "side.h"
// WP-156 fix round 5 (the fifth review's r04): a mark meets a row only with the
// row's entity. The concept's call `mk(t)` is not walked; its specialisation's
// row binds `legacy::mk` on side A and nothing on side B, and the requirement
// leaves a mark of another entity at the row's location. Joined by location
// only, both sides' rows would be met and the operand unit would be equal.
namespace legacy { struct X {}; }
#ifndef B
namespace legacy { int mk(X *); }
#else
namespace other { int mk(legacy::X *); }
#endif
template <class T> concept K = requires (T *t) { mk(t); } || sizeof(T) > 0;
static_assert(K<legacy::X>);
