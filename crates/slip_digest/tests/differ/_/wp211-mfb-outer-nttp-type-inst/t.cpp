// std: c++20
#include "side.h"
// WP-211 (MF-B, eq_q1_spec_rows_outer_nttp_type_V): instantiated class template with outer-param NTTP type.
namespace N {
template<int v> struct Y;
template<class V> struct S {
#ifdef B
  template<V v> friend struct N::Y;
#else
  template<V v> friend struct Y;
#endif
};
S<int> s;
}
