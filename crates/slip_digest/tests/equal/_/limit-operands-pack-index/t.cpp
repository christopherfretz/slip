// std: c++26
#include "side.h"
// A limit by name (spec/digest.md §2.3, WP-156; WP-153 §13.2 B7 item 3):
// a pack index after substitution is absent at the pin (the field's type
// is the selected type), so a type name alone in the index moves unseen
// in the instantiated field (`n::S::Y` on side A, `Base::Y` on side B
// under the rename, of the same size): equal. A type name joins no
// expression and no trigger covers the field. A name in the index's
// expression is no longer a limit (WP-156 fix round 4:
// `tests/differ/_/operands-pack-index`). Site 5 is reserved.
struct Base { struct Y { int a; }; };
namespace n { struct S : Base {
#ifdef B
  struct Z { int a; };
#else
  struct Y { int a; };
#endif
}; }
template <class S, class... T> struct P { T...[sizeof(typename S::Y) - 4] f; };
P<n::S, n::S, long> p;
