// std: c++20
#include "side.h"
// WP-126 FR3 (SF2, probe q3e; kills WA1b'): `requires C<U>` against `requires D<U>` on a
// qualified friend: the requires-clause's content, not only its presence.
// clang rejects side B; Kiln accepts it at the pin.
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;
namespace N {
template<class U> requires C<U> class X;
struct S {
#ifdef B
  template<class U> requires D<U> friend class N::X;
#else
  template<class U> requires C<U> friend class N::X;
#endif
};
}
