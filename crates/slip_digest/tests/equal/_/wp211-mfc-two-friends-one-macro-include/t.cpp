// std: c++20
#include "side.h"
// WP-211 (MF-C variant): two friends in one macro defined in an #include.
template<class T> concept C = sizeof(T) > 0;
#include "macros.h"
namespace N {
template<class U> requires C<U> class X;
template<int v> requires (v > 0) struct Y;
struct S {
#ifdef B
  TWO(N::)
#else
  TWO()
#endif
};
}
