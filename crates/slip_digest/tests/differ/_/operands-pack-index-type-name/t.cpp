// std: c++26
#include "side.h"
// A limit by name until WP-156 fix round 6 (spec/digest.md §2.3; WP-153
// §13.2 B7 item 3; was `equal/_/limit-operands-pack-index`): a pack index
// after substitution is absent at the pin (the field's type is the
// selected type), and a type name joins no expression and no trigger
// covers the field. The specialisation's own row of the dependent
// `S::Y` is written whatever its slot (ruling 1, option (b)): `n::S::Y`
// on side A, `Base::Y` on side B under the rename, of the same size.
// A name in the index's expression is `tests/differ/_/operands-pack-index`
// (fix round 4); one that does not depend on the template is the
// pattern's (`operands-pack-index-type-name-not-dependent`). Site 5 is
// reserved.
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
