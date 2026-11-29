// std: c++26
#include "side.h"
// A limit by name until WP-156 fix round 4 (spec/digest.md §2.3; WP-153
// §13.2 B7 item 3; was `equal/_/limit-operands-pack-index`): a pack index
// after substitution is absent at the pin (the field's type is the
// selected type), so no stream walks the name in the index. The
// specialisation's own row (Kiln §18.9) of the dependent `S::s` is a
// site-9 entry of the instantiated field's operand unit (ruling 1):
// `n::S::s` on side A, `Base::s` on side B under the rename. The pattern
// spells the dependent name the same. Site 5 is reserved.
struct Base { static int s(); };
namespace n { struct S : Base {
#ifdef B
  static int h();
#else
  static int s();
#endif
}; }
template <class S, class... T> struct P { T...[sizeof(S::s()) - 4] f; };
P<n::S, n::S, long> p;
