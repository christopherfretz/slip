// std: c++20
#include "side.h"
// WP-211 (include-mid-head meaning change): included requires-clause changes D<U> -> E<U>.
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;
template<class T> concept E = sizeof(T) > 2;
namespace N {
template<class U> class X;
template<class V> struct S {
  template<class U> requires C<U>
#include "mid.h"
  friend class N::X;
};
}
