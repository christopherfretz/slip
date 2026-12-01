// errors: yes
// std: c++20
#include "side.h"
// WP-126 FR3 variant negative: another concept through a macro argument.
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;
#define FR(CC, Q) template<class U> requires CC<U> friend class Q
namespace N {
template<class U> requires C<U> class X;
struct S {
  FR(D, N::X);
};
}
