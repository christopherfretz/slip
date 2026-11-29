// std: c++20
#include "side.h"
// WP-126 FR3 (MF1, probe o2): requalifying a namespace-scope friend class template
// whose head has `requires C<U>`: the head's names are the friend's on both sides
// (`operands::ledger::FriendHeads`), met by its key-form head (`Walk::head_claims`).
template<class T> concept C = sizeof(T) == 4;
namespace N {
template<class U> requires C<U> class X;
struct S {
#ifdef B
  template<class U> requires C<U> friend class N::X;
#else
  template<class U> requires C<U> friend class X;
#endif
};
}
