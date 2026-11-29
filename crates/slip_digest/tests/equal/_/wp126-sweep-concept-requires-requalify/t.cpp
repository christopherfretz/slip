// std: c++20
#include "side.h"
// WP-126 FR2 adversarial sweep finding, fixed in FR3 (MF1; the review's probe
// q3a): requalifying a namespace-scope friend class template whose head carries
// a concept-id `requires C<U>`. Kiln gives the head's names to the friend's
// redeclaration of `N::X` on side A and to `N::S` on side B (Kiln `spec/ast.md`
// §18.3); both are the friend's (`operands::ledger::FriendHeads`), and its
// key-form head meets them (`Walk::head_claims`), so no side has an operand unit.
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
