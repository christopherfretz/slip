// std: c++20
#include "side.h"
// WP-211 (MF-C variant): member friend beside namespace friend in one macro.
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;
#define BOTH(qm, qn) template<class U> requires D<U> friend struct qm In; template<class U> requires C<U> friend class qn X;
namespace N {
template<class U> requires C<U> class X;
template<class T> struct O {
  template<class U> requires D<U> struct In;
  template<class V> struct S {
#ifdef B
    BOTH(O::, N::)
#else
    BOTH(, )
#endif
  };
};
}
