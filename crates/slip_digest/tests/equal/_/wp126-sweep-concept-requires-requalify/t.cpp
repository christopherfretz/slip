// std: c++20
#include "side.h"
// WP-126 FR2 adversarial sweep finding (WP-156 L3 x Kiln written_refs):
// requalifying a namespace-scope friend class template whose head carries a
// concept-id `requires C<U>` compares equal on N::X, N::S and N::S::<friend N::X>,
// but Kiln's written_refs attaches `C` to `N::X`'s friend redecl on side A
// (unmet -> `N::X::<operands>`) and to `N::S` on side B (unmet -> `N::S::<operands>`).
template<class T> concept C = sizeof(T) > 0;
namespace N {
template<class U = int> requires C<U> class X;
struct S {
#ifdef B
  template<class U> requires C<U> friend class N::X;
#else
  template<class U> requires C<U> friend class X;
#endif
};
}
