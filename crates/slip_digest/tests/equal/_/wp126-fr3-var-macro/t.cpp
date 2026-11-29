// std: c++20
#include "side.h"
// WP-126 FR3 variant: the whole friend in a macro, and its head alone in a macro
// (`FriendHeads` compares file locations, `SourceManager::expansion_loc`).
template<class T> concept C = sizeof(T) > 0;
#define FR(Q) template<class U> requires C<U> friend class Q
#define HD template<int v> requires (v > 0)
namespace N {
template<class U> requires C<U> class X;
template<int v> requires (v > 0) struct Y;
struct S {
#ifdef B
  FR(N::X);
  HD friend struct N::Y;
#else
  FR(X);
  HD friend struct Y;
#endif
};
}
